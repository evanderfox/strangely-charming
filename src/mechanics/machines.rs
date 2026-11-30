use mod_api::*;

struct TickingInventory;

#[mod_api::sunrise_part]
impl BlockPart for TickingInventory {}

#[mod_api::sunrise_part]
impl BlockEntityPart for TickingInventory {
}

pub fn register(registrar: &mut dyn Registrar) {
    for (id, slots) in [
        ("exact_center_chute", 1),
        ("auto_dropper", 9),
        ("auto_dispenser", 9),
    ] {
        let name = format!("strangely_charming:{id}");
        let block = registrar.block_key(&name);
        let entity = registrar.block_entity_type(id).blocks(&[&name]).build();
        let indices: Vec<_> = (0..slots).collect();
        let mut container = ModContainer::default();
        container.slots = slots;
        container.faces = std::array::from_fn(|_| indices.clone());
        container.inputs = indices.clone();
        container.outputs = indices;
        container.menu = Some(name);
        registrar.block_container(&block, container);
        registrar
            .block_entity_part(&entity, TickingInventory)
            .expect("register automatic inventory");
    }
}

pub fn register_screens(registrar: &mut dyn Registrar) {
    use std::sync::Arc;
    for (menu, width) in [
        ("exact_center_chute", 1),
        ("auto_harvest_beehive", 1),
        ("auto_dropper", 3),
        ("auto_dispenser", 3),
    ] {
        let factory = move |_: &dyn ClientHost, _: MenuScreenOpen<'_>| {
            let rows = if width == 1 { 1 } else { 3 };
            let slots = (0..width * rows)
                .map(|index| {
                    let position = if width == 1 {
                        [80., 35.]
                    } else {
                        [62. + 18. * (index % width) as f32, 17. + 18. * (index / width) as f32]
                    };
                    Some(ScreenSlot { position, no_item_icon: None })
                })
                .collect();
            Some(MenuScreen::new(MenuScreenLayout {
                width: 176., height: 166., inventory_x: 8., inventory_y: 84., slots,
                ..Default::default()
            }))
        };
        registrar.register_menu_screen(&format!("strangely_charming:{menu}"), Arc::new(factory))
            .expect("register automatic inventory screen");
    }
}
