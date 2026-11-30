use mod_api::*;
pub enum Plant {
    Briar,
    Leaves,
    Sapling,
}
#[mod_api::sunrise_part]
impl BlockPart for Plant {
    fn entity_inside(&self, _: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        if matches!(self, Self::Briar) && event.kind == "minecraft:player" {
            event.run_before(InsideEffect::Freeze, |body| { body.make_stuck_in_block([0.8, 0.75, 0.8]); });
        }
    }

    fn random_tick(&self, h: &mut dyn LevelWriteHost, e: &mut RandomTickEvent) -> Flow {
        let pos = [e.pos.x, e.pos.y, e.pos.z];
        let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS;
        match self {
            Self::Briar => {
                for n in 0..3 {
                    if h.block_state_id(&format!("strangely_charming:red_briar[age={n}]"))
                        == Some(e.state)
                    {
                        h.set_block_property(pos, "age", &(n + 1).to_string(), flags);
                        break;
                    }
                }
            }
            Self::Leaves => {
                if let Some(s) =
                    h.block_state_id("strangely_charming:redbark_leaves_fruiting[persistent=true]")
                {
                    h.set_block(pos, s, flags);
                }
            }
            Self::Sapling => {
                let Some(air) = h.block_state_id("minecraft:air") else {
                    return Flow::Cancel;
                };
                let shape = crate::trees::shape(0, pos, true);
                // Validate the whole tree before consuming the sapling or changing any block.
                if shape
                    .iter()
                    .any(|(p, _)| *p != pos && h.block_state(*p) != Some(air))
                {
                    return Flow::Cancel;
                }
                let states: Vec<_> = crate::trees::STATES
                    .iter()
                    .map(|s| h.block_state_id(s))
                    .collect();
                if states.iter().any(Option::is_none) {
                    return Flow::Cancel;
                }
                for (p, material) in shape {
                    h.set_block(p, states[material].unwrap(), flags);
                }
            }
        }
        Flow::Cancel
    }
}

static LAST: std::sync::Mutex<std::collections::BTreeMap<u128, (String, [f64; 3])>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

pub fn forget_player(id: u128) {
    LAST.lock().unwrap().remove(&id);
}

pub fn player_thorns(h: &mut dyn ServerHost, player: PlayerRef) {
    let Some(level) = player.level(h) else { return; };
    let Some(at) = player.entity().position(h) else { return; };
    let dimension = level.dimension_id();
    let old = LAST.lock().unwrap().insert(player.uuid(), (dimension.into(), at));
    let Some((previous_level, previous)) = old else { return; };
    let motion = (at[0] - previous[0]).abs().max((at[2] - previous[2]).abs());
    if previous_level != dimension || !(0.003..=2.).contains(&motion)
        || !matches!(player.game_mode(h), Some(GameMode::Survival | GameMode::Adventure))
    {
        return;
    }
    let low = [(at[0] - 0.299).floor() as i32, at[1].floor() as i32, (at[2] - 0.299).floor() as i32];
    let high = [(at[0] + 0.299).floor() as i32, (at[1]+1.79).floor() as i32, (at[2] + 0.299).floor() as i32];
    for x in low[0]..=high[0] {
        for y in low[1]..=high[1] {
            for z in low[2]..=high[2] {
                let pos = [x,y,z];
                if level.block(h, pos).is_some_and(|b| b.id(h).as_deref() == Some("strangely_charming:red_briar"))
                    && level.block_property(h, pos, "age").is_some_and(|age| age != "0")
                {
                    let _ = player.entity().hurt(h, "minecraft:sweet_berry_bush", 1., None, None);
                    return;
                }
            }
        }
    }
}
