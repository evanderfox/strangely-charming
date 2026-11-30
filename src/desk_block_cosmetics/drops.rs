fn desk_block_drops(
    level: &mut GameLevel<'_>,
    pos: BlockPos,
    state: BlockStateId,
    breaker: Option<u128>,
    tool: Option<&ItemStack>,
    block_entity: BlockDropEntity<'_>,
    stacks: Vec<ItemStack>,
    exp_to_drop: Option<u32>,
) -> BlockDrops {
    let mut items = stacks
        .into_iter()
        .filter(|stack| &*stack.item != "minecraft:air" && stack.count > 0)
        .filter_map(|stack| {
            let position = admitted_pop_position(
                &mut level.world.random,
                [pos.x, pos.y, pos.z],
                level.rules.block_drops,
            )?;
            let random = prepare_item_random(None);
            Some(BlockItemDrop {
                random: Some(random),
                stack,
                position,
                velocity: random.velocity,
                pickup_delay: 10,
                state: DropState::default(),
            })
        })
        .collect();
    // An explicit global override is applied as given.
    let mut experience = exp_to_drop.unwrap_or_else(|| {
        level.block_break_experience(pos, state, breaker, tool, block_entity)
    });
    let mut canceled = false;
    if level.native_authoritative
        && mod_api::__private::listened(mod_api::HookId::BlockDrops)
        && let Ok(api_state) = state.try_into_api()
    {
        let tool_metadata = tool.and_then(|stack| {
            if stack.count == 0 || &*stack.item == "minecraft:air" {
                return None;
            }
            match crate::game::api_values::stack_read_metadata(stack) {
                Ok(metadata) => Some(metadata),
                Err(error) => {
                    log::warn!(
                        "block_drops at {pos:?}: omitting unrepresentable tool '{}' (count {}): {error:?}",
                        stack.item,
                        stack.count,
                    );
                    None
                }
            }
        });
        let (block_entity_ref, breaker_entity) =
            level.drop_event_refs(pos, breaker, block_entity);
        let block_entity_data = match block_entity {
            BlockDropEntity::Saved(data) => Some(data),
            BlockDropEntity::Resident(_, data) if block_entity_ref.is_none() => data,
            BlockDropEntity::None | BlockDropEntity::Resident(..) => None,
        };
        let project_tool = |metadata| {
            tool.and_then(|stack| crate::game::api_values::project_stack(stack, metadata).ok())
        };
        let tool_view = tool_metadata
            .map(|metadata| mod_api::ItemStackView::resident(metadata, &project_tool));
        let mut drops_access = EnginePreparedDrops {
            items: &mut items,
            items_registry: level.items,
        };
        level.native_block_drops(mod_api::__private::BlockDropsCall {
            dimension: level.dimension,
            pos,
            state: api_state,
            breaker,
            breaker_entity,
            block_entity: block_entity_ref,
            block_entity_data,
            tool: tool_view,
            drops: mod_api::PreparedBlockDrops::new(&mut drops_access),
            experience: &mut experience,
            cancel: &mut canceled,
        });
    }
    if canceled || !level.rules.block_drops {
        items.clear();
        experience = 0;
    }
    let mut vanilla = BlockDrops {
        items,
        experience,
        canceled,
    };
    use sunrise_core::nbt::Tag;
    if !level.native_authoritative || vanilla.items.is_empty() {
        return vanilla;
    }
    let block = level.facts.get(state).name.clone();
    let Some(entry) = crate::game::desk_block_cosmetics::recover(level, pos, &block) else {
        return vanilla;
    };
    let Some(Tag::String(item)) = entry.get(&"item".into()) else {
        return vanilla;
    };
    let target = item.to_string_lossy();
    let Some(drop) = vanilla
        .items
        .iter_mut()
        .find(|drop| drop.stack.item.as_ref() == target)
    else {
        return vanilla;
    };
    // A single recorded placement owns one copy of the item, even if the
    // loot rule rolls multiple copies.
    if drop.stack.count > 1 {
        drop.stack.count -= 1;
        let mut decorated = drop.clone();
        decorated.stack.count = 1;
        crate::game::desk_block_cosmetics::restore(&mut decorated.stack, &entry);
        vanilla.items.push(decorated);
    } else {
        crate::game::desk_block_cosmetics::restore(&mut drop.stack, &entry);
    }
    vanilla
}
