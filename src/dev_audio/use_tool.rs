// Based on the corresponding Sunrise bdad86d function. Keep vanilla behavior
// outside the Strangely Charming entry check and audio bridge.
fn compat_use_tool(game: &mut Game<'_>, stack: &ItemStack, allow_block_actions: bool) -> Result<sunrise_client::first_person::UseResult> {
    fn drain_waterproof_redstone(
        game: &mut Game<'_>,
        stack: &ItemStack,
    ) -> std::ops::ControlFlow<Result<sunrise_client::first_person::UseResult>> {
        use sunrise_client::first_person::UseResult;
        if stack.item.as_ref() != "minecraft:bucket"
            || matches!(game.guest_use, Some(GuestUse::OnBlock { .. }))
        {
            return std::ops::ControlFlow::Continue(());
        }
        let Some(hit) = game.bucket_hit() else {
            return std::ops::ControlFlow::Continue(());
        };
        let [x, y, z] = hit.pos;
        let state = game.world.block(x, y, z);
        if !strangely_charming::mechanics::waterproof(game.res.facts().get(state).name.as_ref()) {
            return std::ops::ControlFlow::Continue(());
        }
        let Some(dry) = game
            .with_props(state, &[("waterlogged", "false")])
            .filter(|dry| *dry != state)
        else {
            return std::ops::ControlFlow::Continue(());
        };
        if game.bucket_use_refused(hit.pos) {
            return std::ops::ControlFlow::Break(Ok(UseResult::Fail));
        }
        let mut canceled = false;
        game.native_fill_bucket(stack, hit.pos, &mut canceled);
        if canceled {
            return std::ops::ControlFlow::Break(Ok(UseResult::Fail));
        }
        if let Err(error) = game.level_set(hit.pos, dry) {
            return std::ops::ControlFlow::Break(Err(error));
        }
        game.award_stat("used", "minecraft:bucket", 1);
        let at = hit.pos.map(|coordinate| coordinate as f64 + 0.5);
        crate::game::sc_dev_audio::play(game, "minecraft:item.bucket.fill", Some(at), 1.0, 1.0);
        game.post_block_game_event("minecraft:fluid_pickup", hit.pos, game.sculk_actor(), None);
        let filled = ItemStack::new("minecraft:water_bucket", 1);
        game.filled_result(filled.clone());
        game.trigger_item("minecraft:filled_bucket", &filled);
        std::ops::ControlFlow::Break(Ok(UseResult::Success { swing: true }))
    }
    if let std::ops::ControlFlow::Break(result) = drain_waterproof_redstone(game, stack) {
        return result;
    }

    use sunrise_client::first_person::UseResult;
    let item = stack.item.trim_start_matches("minecraft:").to_owned();
    let at = |p: [i32; 3]| {
        [
            f64::from(p[0]) + 0.5,
            f64::from(p[1]) + 0.5,
            f64::from(p[2]) + 0.5,
        ]
    };
    // BucketItem has no useOn: a guest's UseItemOn leaves it to UseItem.
    let bucket = sunrise_client::items::bucket_contents(&stack.item);
    if matches!(game.guest_use, Some(GuestUse::OnBlock { .. }))
        && (item == "bucket" || bucket.is_some())
    {
        return Ok(UseResult::Pass);
    }
    if item == "bucket" {
        let Some(hit) = game.bucket_hit() else {
            return Ok(UseResult::Pass);
        };
        // `BucketItem.use`: `level.mayInteract` and `mayUseItemAt`.
        if game.bucket_use_refused(hit.pos) {
            return Ok(UseResult::Fail);
        }
        let mut canceled = false;
        game.native_fill_bucket(stack, hit.pos, &mut canceled);
        if canceled {
            return Ok(UseResult::Fail);
        }
        if game.is_powder_snow(hit.pos) {
            game.pick_up_powder_snow(hit.pos)?;
            return Ok(UseResult::Success { swing: true });
        }
        // `BucketPickup.pickupBlock`: a fluid source, a waterlogged block
        // or powder snow. A block that gives nothing fails the click.
        let pos = BlockPos::new(hit.pos[0], hit.pos[1], hit.pos[2]);
        let creative = game.creative;
        let Some(filled) =
            game.with_level(|b, level, ticks| b.bucket_pickup(level, ticks, pos, creative))
        else {
            return Ok(UseResult::Fail);
        };
        game.process_level_events()?;
        // `player.awardStat(Stats.ITEM_USED.get(this))`,
        // `getPickupSound` and `level.gameEvent(player, FLUID_PICKUP)`.
        game.award_stat("used", "minecraft:bucket", 1);
        let sound = if filled == "minecraft:lava_bucket" {
            "minecraft:item.bucket.fill_lava"
        } else {
            "minecraft:item.bucket.fill"
        };
        crate::game::sc_dev_audio::play(game, sound, Some(at(hit.pos)), 1.0, 1.0);
        game.post_block_game_event(
            "minecraft:fluid_pickup",
            hit.pos,
            Some(sunrise_client::mobs::Who::Player),
            None,
        );
        let filled = ItemStack::new(filled, 1);
        game.filled_result(filled.clone());
        game.trigger_item("minecraft:filled_bucket", &filled);
        return Ok(UseResult::Success { swing: true });
    }
    // BucketItem.use has its own ray, even when the crosshair hits an entity.
    if !allow_block_actions && bucket.is_none() {
        return Ok(UseResult::Pass);
    }
    let hit = if bucket.is_some() {
        game.item_pick()
    } else {
        game.pick()
    };
    let Some(hit) = hit else {
        return Ok(UseResult::Pass);
    };
    let clicked = game.world.block(hit.pos[0], hit.pos[1], hit.pos[2]);
    if let Some((content, sound, mob)) = bucket {
        if game.bucket_use_refused(hit.pos) {
            return Ok(UseResult::Fail);
        }
        let target = game.bucket_target(content, &hit);
        // `mayUseItemAt(blockPos2)`: a block that refuses the fluid passes
        // it to the block beside, so a mod hears that block too (powder
        // snow places like a block and never goes there).
        let beside_too = content != BucketContent::Powder && hit.beside() != target;
        if game.bucket_empty_cancelled(stack, target)
            || beside_too && game.bucket_empty_cancelled(stack, hit.beside())
        {
            return Ok(UseResult::Fail);
        }
        if let Some(result) = game.player_empty_contents(stack, target, &hit) {
            return Ok(result);
        }
        let pos = BlockPos::new(target[0], target[1], target[2]);
        let [x, y, z] = hit.beside();
        let beside = Some(BlockPos::new(x, y, z));
        // `Player.isShiftKeyDown`: a block that refuses the fluid (any
        // non-air block under Shift) passes it to the block beside, where
        // Shift no longer counts.
        let sneaking = game.held_mapping(Mapping::Sneak);
        let emptied = game.empty_player_bucket(pos, beside, content, sound, sneaking);
        game.process_level_events()?;
        let Some(emptied) = emptied else {
            return Ok(UseResult::Fail);
        };
        if game.dimension_type().water_evaporates && content.is_water() {
            game.evaporation_smoke([emptied.x, emptied.y, emptied.z]);
        }
        // `BucketItem.emptyContents` uses `playSound(player, …)`: the
        // actor's client already played the empty / evaporate sound from
        // its DryLevel prediction (#4684).
        game.keep_guest_bucket_sounds(sound);
        if let Some(kind) = mob {
            if let Some(id) = game.spawn_mob_at(kind, (target[0], target[1], target[2]), true) {
                game.mob_placed(id, stack)?;
            }
            game.post_block_game_event(
                "minecraft:entity_place",
                target,
                game.sculk_actor(),
                None,
            );
        }
        game.trigger_block("minecraft:placed_block", target, stack);
        game.bucket_emptied(&stack.item);
        return Ok(UseResult::Success { swing: true });
    }
    if game.may_use_on(hit.pos) && game.use_block_transformer(stack, &hit)? {
        return Ok(UseResult::Success { swing: true });
    }
    if game.may_use_on(hit.pos) && item == "honeycomb" {
        let registry = game.pack.assets.registry;
        let old = registry.state(clicked);
        if let Some(state) = game.honeycomb_waxed(clicked) {
            let other = old.and_then(|old| storage::chest_connected_pos(old, hit.pos));
            // HoneycombItem.useOn: ITEM_USED_ON_BLOCK before the swap.
            game.trigger_block("minecraft:item_used_on_block", hit.pos, stack);
            game.level_set(hit.pos, state)?;
            let source = game
                .lan_acting_uuid
                .map(sunrise_world::level::LevelEventPlayer);
            game.level_event_from(source, 3003, hit.pos, 0);
            game.wax_on_sound(at(hit.pos));
            // HoneycombItem.useOn's game event, and ItemStack.useOn's used statistic.
            game.post_block_game_event(
                "minecraft:block_change",
                hit.pos,
                game.sculk_actor(),
                Some(state),
            );
            // A double chest's other half: its game event and particles, and
            // a second sound from the clicked block.
            if let Some(other) = other {
                let now = game.world.block(other[0], other[1], other[2]);
                game.post_block_game_event(
                    "minecraft:block_change",
                    other,
                    game.sculk_actor(),
                    Some(now),
                );
                game.level_event_at(3003, other, 0);
                game.wax_on_sound(at(hit.pos));
            }
            game.award_stat("used", &stack.item, 1);
            if !game.creative {
                game.consume_held();
            }
            return Ok(UseResult::Success { swing: true });
        }
    }
    if item == "flint_and_steel" || item == "fire_charge" {
        if !game.may_build() && !game.can_place_on_in_adventure(hit.pos) {
            return Ok(UseResult::Fail);
        }
        if let Some(lit) = game.fire_starter_lit(&hit, stack, true)? {
            game.level_set(hit.pos, lit)?;
            let sound = if item == "fire_charge" {
                "minecraft:item.firecharge.use"
            } else {
                "minecraft:item.flintandsteel.use"
            };
            let pitch = sunrise_client::items::fire_starter_pitch(
                item == "fire_charge",
                &mut game.world.random,
            );
            game.play_block_use_sound(sound, at(hit.pos), pitch);
            // FlintAndSteelItem / FireChargeItem.useOn: BLOCK_CHANGE at the lit block,
            // and ItemStack.useOn's used statistic.
            game.post_block_game_event(
                "minecraft:block_change",
                hit.pos,
                game.sculk_actor(),
                None,
            );
            game.award_stat("used", &stack.item, 1);
            if item == "fire_charge" {
                game.consume_held();
            } else {
                game.damage_held(1);
            }
            return Ok(UseResult::Success { swing: true });
        }
        let target = [
            hit.pos[0] + hit.face[0],
            hit.pos[1] + hit.face[1],
            hit.pos[2] + hit.face[2],
        ];
        if game.can_place_used_fire(target) {
            // With mods, the fire goes in and `BaseFireBlock.onPlace`
            // fills the frame, as vanilla's order is, so that
            // `portal_spawn` is asked once, where vanilla asks it.
            if !mod_api::__private::mods().is_empty() || !game.try_light_portal(target)? {
                game.place_used_fire(target)?;
            }
            let sound = sunrise_client::items::fire_starter_sound(item == "fire_charge");
            let pitch = sunrise_client::items::fire_starter_pitch(
                item == "fire_charge",
                &mut game.world.random,
            );
            game.play_block_use_sound(sound, at(target), pitch);
            // BLOCK_PLACE: flint and steel names the clicked block, a fire charge the
            // fire. Then ItemStack.useOn's used statistic.
            let placed_at = if item == "fire_charge" {
                target
            } else {
                hit.pos
            };
            game.post_block_game_event(
                "minecraft:block_place",
                placed_at,
                game.sculk_actor(),
                None,
            );
            game.award_stat("used", &stack.item, 1);
            if item == "fire_charge" {
                game.consume_held();
            } else {
                game.damage_held(1);
            }
            return Ok(UseResult::Success { swing: true });
        }
        return Ok(UseResult::Fail);
    }
    Ok(UseResult::Pass)

}
