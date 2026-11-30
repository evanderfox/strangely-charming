use mod_api::*;

struct Strippable(BlockKey);

#[mod_api::sunrise_part]
impl BlockPart for Strippable {
    fn tool_modified_state(&self, host: &dyn Host, event: &mut ToolModifiedStateEvent<'_>) -> Flow {
        if event.tool.ability == ToolAbility::AxeStrip {
            let states = host.block_states();
            if let Ok(Some(axis)) = event.state.property(&states, "axis") {
                *event.final_state = BlockState::of(&states, self.0, &[])
                    .and_then(|state| state.with(&states, "axis", axis))
                    .ok();
            }
        }
        Flow::Continue
    }
}

struct DoorBarrier;

#[mod_api::sunrise_part]
impl BlockPart for DoorBarrier {
    fn block_path_type(&self, _: &dyn LevelHost, _: &mut BlockPathTypeEvent) -> Option<PathType> {
        Some(PathType::Blocked)
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    for (raw, stripped) in [
        ("strangely_charming:redbark_log", "strangely_charming:stripped_redbark_log"),
        ("strangely_charming:redbark_wood", "strangely_charming:stripped_redbark_wood"),
    ] {
        let raw = registrar.block_key(raw);
        let stripped = registrar.block_key(stripped);
        registrar.block_part(raw, Strippable(stripped));
    }
    let door = registrar.block_key("strangely_charming:player_only_door");
    registrar.block_part(door, DoorBarrier);
}
