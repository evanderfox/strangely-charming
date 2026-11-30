use mod_api::*;

pub const ID: &str = "strangely_charming:temple_ashlar_brazier";

pub fn register(registrar: &mut dyn Registrar) {
    let block = registrar.block_key(ID);
    let damage = registrar.damage_type_key("minecraft:hot_floor");
    registrar.block_part(block, Brazier(damage));
}

struct Brazier(DamageTypeKey);

#[mod_api::sunrise_part]
impl BlockPart for Brazier {
    fn step_on(&self, side: LevelRandomSide<'_>, event: &mut StepOnEvent<'_>) {
        let LevelRandomSide::Server(level) = side else { return };
        if !event.stepping_carefully && level.entity_type_is_living(event.kind) == Some(true) {
            event.write_entity(EntityWrite::Hurt { damage_type: self.0, amount: 1.0 });
        }
    }
}
