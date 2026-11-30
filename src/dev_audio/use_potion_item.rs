// Based on the corresponding Sunrise bdad86d function. Keep vanilla behavior
// outside the Strangely Charming entry check and audio bridge.
fn compat_use_potion_item(game: &mut Game<'_>, stack: &ItemStack) -> sunrise_client::Result<bool> {
    fn greater_potion_throw(
        game: &mut Game<'_>,
        stack: &ItemStack,
    ) -> core::ops::ControlFlow<sunrise_client::Result<bool>> {
        use core::ops::ControlFlow::{Break, Continue};
        use sunrise_core::nbt::{Compound, Tag};

        let (kind, seconds) = match &*stack.item {
            "strangely_charming:splash_greater_invisibility" => ("minecraft:splash_potion", 90),
            "strangely_charming:splash_long_greater_invisibility" => ("minecraft:splash_potion", 240),
            "strangely_charming:lingering_greater_invisibility" => ("minecraft:lingering_potion", 90),
            "strangely_charming:lingering_long_greater_invisibility" => ("minecraft:lingering_potion", 240),
            _ => return Continue(()),
        };
        let effect: Compound = [
            ("id".into(), Tag::String("minecraft:invisibility".into())),
            ("amplifier".into(), Tag::Int(strangely_charming::mechanics::GREATER_AMPLIFIER)),
            ("duration".into(), Tag::Int(seconds * 20)),
            ("show_particles".into(), Tag::Byte(0)),
            ("show_icon".into(), Tag::Byte(1)),
        ].into();
        let contents: Compound = [
            ("custom_color".into(), Tag::Int(16185078)),
            ("custom_effects".into(), Tag::List(vec![Tag::Compound(effect)])),
        ].into();
        // Sunrise Dispatch keys thrown potions by the vanilla ID. Only the
        // projectile receives this converted stack. Vanilla consumes the actual
        // held item and handles the throw, impact, cloud, and multiplayer events.
        let components = Tag::Compound([("minecraft:potion_contents".into(), Tag::Compound(contents))].into());
        let (_, extra) = sunrise_client::item_data::decode_components(Some(&components));
        let projectile = ItemStack { item: kind.into(), extra, ..stack.clone() };
        Break(game.use_potion_item(&projectile))
    }
    if let std::ops::ControlFlow::Break(result) = greater_potion_throw(game, stack) {
        return result;
    }

    match &*stack.item {
        "minecraft:potion" | "minecraft:ominous_bottle" => {
            game.start_using_item();
            Ok(true)
        }
        "minecraft:splash_potion"
        | "minecraft:lingering_potion"
        | "minecraft:experience_bottle" => {
            let Some(eye) = game.eye_position() else {
                return Ok(true);
            };
            let pitch = 0.4 / (game.world.random.next_float() * 0.4 + 0.8);
            let (sound, power) = match &*stack.item {
                "minecraft:splash_potion" => ("minecraft:entity.splash_potion.throw", 0.5),
                "minecraft:experience_bottle" => {
                    ("minecraft:entity.experience_bottle.throw", 0.7)
                }
                _ => ("minecraft:entity.lingering_potion.throw", 0.5),
            };
            crate::game::sc_dev_audio::play(game, sound, Some(eye), 0.5, pitch);
            // Projectile.shootFromRotation(xRot, yRot, -20, power, 1.0), with
            // what the thrower last moved (getKnownMovement).
            let velocity = game.known_player_movement();
            let on_ground = game.player.as_ref().is_some_and(|p| p.ground.on_ground);
            let one = ItemStack {
                count: 1,
                ..stack.clone()
            };
            let mut shot =
                thrown_projectile(one, Vec3::new(eye[0], eye[1] - 0.1, eye[2]), true);
            shot.shoot_from_rotation(
                game.pitch, game.yaw, -20.0, power, 1.0, velocity, on_ground,
            );
            shot.guest = game.lan_acting;
            game.add_fresh_projectile(shot);
            // ThrowablePotionItem.use / ExperienceBottleItem.use: awardStat(ITEM_USED).
            game.award_stat("used", &stack.item, 1);
            game.swing_arm();
            game.consume_held();
            Ok(true)
        }
        "minecraft:glass_bottle" => {
            // `BottleItem.use`: before the water check, it looks for a living
            // AreaEffectCloud owned by an EnderDragon within the player's box
            // grown by 2. If one is found, it shrinks the cloud's radius by 0.5,
            // plays item.bottle.fill_dragonbreath at the player, emits
            // GameEvent.FLUID_PICKUP, fires PLAYER_INTERACTED_WITH_ENTITY on the
            // cloud, and turns one bottle into dragon_breath.
            if let Some(player) = game.player.as_ref()
                && let Some(cloud_at) =
                    collect_dragon_breath(player.bounds(), &mut game.breath_clouds)
            {
                let player_pos = [player.position.x, player.position.y, player.position.z];
                crate::game::sc_dev_audio::play(game, "minecraft:item.bottle.fill_dragonbreath",
                    Some(player_pos),
                    1.0,
                    1.0,
                );
                game.post_entity_event("minecraft:fluid_pickup", Who::Player);
                let cloud = sunrise_client::advancements::EntityView {
                    kind: "minecraft:area_effect_cloud".into(),
                    position: cloud_at,
                    ..Default::default()
                };
                game.trigger_item_entity(
                    "minecraft:player_interacted_with_entity",
                    stack,
                    &cloud,
                );
                // BottleItem.turnBottleIntoItem.
                game.award_stat("used", &stack.item, 1);
                game.fill_held(ItemStack::new("minecraft:dragon_breath", 1));
                return Ok(true);
            }
            let Some(hit) = game.pick_fluid() else {
                return Ok(false);
            };
            let state = game.world.block(hit.pos[0], hit.pos[1], hit.pos[2]);
            if game.res.facts().get(state).fluid != sunrise_client::blocks::Fluid::Water {
                return Ok(false);
            }
            // The sound at the player, the game event at the water block.
            let Some(at) = game
                .player
                .as_ref()
                .map(|p| [p.position.x, p.position.y, p.position.z])
            else {
                return Ok(false);
            };
            crate::game::sc_dev_audio::play(game, "minecraft:item.bottle.fill", Some(at), 1.0, 1.0);
            game.post_block_game_event(
                "minecraft:fluid_pickup",
                hit.pos,
                Some(Who::Player),
                None,
            );
            // BottleItem.turnBottleIntoItem.
            game.award_stat("used", &stack.item, 1);
            let water = ItemStack::new("minecraft:potion", 1).with_potion("minecraft:water");
            game.fill_held(water);
            Ok(true)
        }
        _ => Ok(false),
    }

}
