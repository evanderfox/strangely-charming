use mod_api::*;

const WIRE: &str = "strangely_charming:instant_wire";
const TORCH: &str = "strangely_charming:rune_torch";
const WALL_TORCH: &str = "strangely_charming:rune_wall_torch";

fn level_host<'a>(side: LevelSide<'a>) -> &'a dyn LevelHost {
    match side {
        LevelSide::Client(level) => level,
        LevelSide::Server(level) => level,
    }
}

fn supports_wire(level: &dyn LevelHost, below: [i32; 3]) -> Option<bool> {
    match level.state_block(level.block_state(below)?)? {
        "minecraft:hopper" => Some(true),
        WIRE => Some(false),
        _ => level.block_face_sturdy(below, BlockFace::Up, SupportType::Full),
    }
}

struct Wire;

#[mod_api::sunrise_part]
impl BlockPart for Wire {
    fn can_survive(&self, side: LevelSide<'_>, event: &mut CanSurviveEvent) -> Option<bool> {
        supports_wire(level_host(side), [event.pos.x, event.pos.y - 1, event.pos.z])
    }

    fn state_for_placement(
        &self,
        side: LevelSide<'_>,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let level = level_host(side);
        let context = event.context;
        let clicked = [context.hit_pos.x, context.hit_pos.y, context.hit_pos.z];
        if level.state_block(level.block_state(clicked)?)? == WIRE {
            return Some(None);
        }
        let below = [context.pos.x, context.pos.y - 1, context.pos.z];
        (supports_wire(level, below) == Some(false)).then_some(None)
    }
}

struct Torch {
    item: ItemKey,
    floor: BlockKey,
    wall: BlockKey,
    water: FluidKey,
    flowing_water: FluidKey,
}

#[mod_api::sunrise_part]
impl BlockPart for Torch {
    fn state_for_placement(
        &self,
        side: LevelSide<'_>,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let context = event.context;
        if context.item != Some(self.item) {
            return None;
        }

        let level = level_host(side);
        let wall_first = matches!(level.state_block(event.state)?, WALL_TORCH | "minecraft:redstone_wall_torch");
        let candidates = [
            context.face, Direction::Up, Direction::North, Direction::East,
            Direction::South, Direction::West,
        ];
        let mut mounted = None;
        for direction in candidates {
            let (face, support_type, facing) = match direction {
                Direction::Down => continue,
                Direction::Up if wall_first => continue,
                Direction::Up => (BlockFace::Up, SupportType::Center, None),
                Direction::North => (BlockFace::North, SupportType::Full, Some("north")),
                Direction::East => (BlockFace::East, SupportType::Full, Some("east")),
                Direction::South => (BlockFace::South, SupportType::Full, Some("south")),
                Direction::West => (BlockFace::West, SupportType::Full, Some("west")),
            };
            let [dx, dy, dz] = direction.opposite().normal();
            let support = [context.pos.x + dx, context.pos.y + dy, context.pos.z + dz];
            if level.block_face_sturdy(support, face, support_type)? {
                mounted = Some(match facing {
                    Some(facing) => level.state_with_property(level.block_state_default(self.wall)?, "facing", facing)?,
                    None => level.block_state_default(self.floor)?,
                });
                break;
            }
        }
        let wet = !event.fluid.is_empty()
            && matches!(event.fluid.fluid, fluid if fluid == self.water || fluid == self.flowing_water);
        Some(mounted.and_then(|state| {
            level.state_with_property(state, "waterlogged", if wet { "true" } else { "false" })
        }))
    }
}

pub fn register(registrar: &mut dyn Registrar) {
    let wire = registrar.block_key(WIRE);
    registrar.block_part(wire, Wire);
    let item = registrar.item_key(TORCH);
    let floor = registrar.block_key(TORCH);
    let wall = registrar.block_key(WALL_TORCH);
    let water = registrar.fluid_key("minecraft:water");
    let flowing_water = registrar.fluid_key("minecraft:flowing_water");
    for block in [floor, wall] {
        registrar.block_part(block, Torch { item, floor, wall, water, flowing_water });
    }
}
