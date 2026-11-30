//! Villager employment is independent of the workstation's player menu.
use mod_api::*;

const LUMBERJACK: &str = "strangely_charming:lumberjack";
const TABLE_SAW: &str = "strangely_charming:woodcutter";

pub fn register(event: &mut RegisterVillagerProfessionsEvent<'_>) {
    register_job(event, LUMBERJACK, TABLE_SAW);
    register_job(event, "strangely_charming:beekeeper", "strangely_charming:auto_harvest_beehive");
}

fn register_job(event: &mut RegisterVillagerProfessionsEvent<'_>, profession: &str, block: &str) {
    let id = |path: &str| Identifier::parse(path).expect("workstation identifier");
    let site = PoiKey(id(block));
    event.professions.register(ProfessionDefinition {
        key: ProfessionKey(id(profession)),
        workstations: vec![ProfessionWorkstation {
            poi: site.clone(),
            block: id(block),
            properties: vec![],
        }],
        held_poi: vec![site.clone()],
        acquirable_poi: vec![site],
        requested_items: vec![],
        secondary_blocks: vec![],
        work_sound: None,
        trades: (1..=5).map(|level| {
            let key = id(&format!("{profession}/level_{level}"));
            (level, TradeSetKey(key))
        }).collect(),
    });
}
