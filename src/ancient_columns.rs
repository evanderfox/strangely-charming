use mod_api::*;

pub const IDS: [&str; 4] = [
    "strangely_charming:ancient_stone_column",
    "strangely_charming:mossy_ancient_stone_column",
    "strangely_charming:cracked_ancient_stone_column",
    "strangely_charming:ruined_ancient_stone_column",
];

pub fn variant(seed: i64, x: i32, y: i32, z: i32, foot: bool) -> usize {
    let roll = crate::regions::hash(seed ^ (i64::from(y) * 8317), x, z);
    let moss = if foot { 30 } else { 10 };
    if roll % 100 < moss {
        return 1;
    }
    match (roll >> 32) % 90 {
        0..=39 => 0,
        40..=69 => 2,
        _ => 3,
    }
}

pub fn place(h: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
    let Some(glyph) = crate::experimentation::circle_glyph(&event.state.block().id(h).owned_id()) else {
        return Flow::Continue;
    };
    let Some(player) = event.placer.and_then(|entity| h.players().server_players()
        .into_iter().find(|p| p.entity() == entity)) else {
        return Flow::Cancel;
    };
    if player.game_mode(h) != Some(GameMode::Creative) {
        return Flow::Cancel;
    }
    let _ = crate::experimentation::preview(h, player, [event.pos.x, event.pos.y, event.pos.z], glyph);
    Flow::Continue
}

pub fn is_cap_drop(h: &dyn ServerHost, entity: EntityRef) -> bool {
    h.item_entity(entity).and_then(|item| item.with_stack(h, |stack| stack.project()).flatten())
        .is_some_and(|stack| crate::experimentation::circle_glyph(&stack.item().id(h).owned_id()).is_some())
}

use crate::dev_compat::{OwnedResourceId as _};
