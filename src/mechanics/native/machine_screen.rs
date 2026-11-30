fn automatic_inventory_screen(menu: &str, block: Option<&str>, screen: &mut Option<mod_api::Screen>) {
    let slots = match block.unwrap_or(menu) {
        "strangely_charming:exact_center_chute" | "strangely_charming:auto_harvest_beehive" => {
            vec![Some([80.0, 35.0])]
        }
        "strangely_charming:auto_dropper" | "strangely_charming:auto_dispenser" => (0..9)
            .map(|slot| {
                Some([
                    62.0 + (slot % 3) as f32 * 18.0,
                    17.0 + (slot / 3) as f32 * 18.0,
                ])
            })
            .collect(),
        _ => return,
    };
    *screen = Some(mod_api::Screen {
        width: 176.0,
        height: 166.0,
        inventory_x: 8.0,
        inventory_y: 84.0,
        slots: slots.into_iter().map(|slot| slot.map(|position| mod_api::ScreenSlot {
            position,
            no_item_icon: None,
        })).collect(),
        ..Default::default()
    });
}
