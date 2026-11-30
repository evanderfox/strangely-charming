fn open_harvest_hive_menu(
    game: &mut Game<'_>,
    pos: [i32; 3],
    held: Option<&ItemStack>,
) -> std::ops::ControlFlow<Result<bool>> {
    use crate::game::general::{GeneralEntityRecord, GeneralTypeEnvelope};
    use mod_api::Host;
    use strangely_charming::mechanics::hive::HIVE;
    use strangely_charming::mechanics::hive_menu::{self, VIEW};
    if !game.is_logical_server()
        || game
            .res
            .facts()
            .get(game.world.block(pos[0], pos[1], pos[2]))
            .name
            .as_ref()
            != HIVE
    {
        return std::ops::ControlFlow::Continue(());
    }
    if game
        .hive_state(pos)
        .is_some_and(|(honey, _)| honey == Some(5))
        && held.is_some_and(|stack| {
            game.stack_shears(stack, ability::SHEARS_HARVEST)
                || &*stack.item == "minecraft:glass_bottle"
        })
    {
        return std::ops::ControlFlow::Continue(());
    }
    let Some(player) = game.native_acting_player() else {
        return std::ops::ControlFlow::Continue(());
    };
    let tag = GeneralEntityRecord {
        position: pos.map(|coordinate| f64::from(coordinate) + 0.5),
        velocity: [0.0; 3],
        rotation: [0.0; 2],
        uuid: sunrise_client::save::random_uuid(),
        envelope: GeneralTypeEnvelope {
            type_key: VIEW.to_owned(),
            payload_version: 1,
            payload_bytes: Vec::new(),
        },
        owner: None, passengers: Vec::new(),
    }
    .to_tag();
    let Some(crate::game::commands::Target::General(id)) = game.spawn_entity_from_nbt(tag) else {
        return std::ops::ControlFlow::Continue(());
    };
    let Some(entity) = game.entity(id) else {
        return std::ops::ControlFlow::Continue(());
    };
    hive_menu::request_open(game, player, pos, entity);
    std::ops::ControlFlow::Break(Ok(true))
}
