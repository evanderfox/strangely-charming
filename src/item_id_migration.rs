use mod_api::*;

include!("item_id_pairs.rs");

pub fn register(registrar: &mut dyn Registrar) {
    for &(old, current) in ITEM_IDS {
        let old_key = registrar.item_key(old);
        let current_key = registrar.item_key(current);
        registrar.item_part(old_key, LegacyItem(current_key));
    }
}

pub fn canonical(id: &str) -> &str {
    ITEM_IDS
        .iter()
        .find_map(|&(old, current)| (old == id).then_some(current))
        .unwrap_or(id)
}

struct LegacyItem(ItemKey);

#[mod_api::sunrise_part]
impl ItemPart for LegacyItem {
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let slot = match event.slot {
            0..=35 => event.slot as u32,
            100..=103 => 36 + (event.slot - 100) as u32,
            -106 => 40,
            _ => return,
        };
        let Some(player) = host.players().acting_player() else {
            return;
        };
        let Some(stack) = event.place.with_stack(host, |view| view.project()).flatten() else { return };
        let Some(mut renamed) = ItemStack::new(self.0, stack.count()) else {
            return;
        };
        if let Some(components) = stack.components()
            && renamed.set_components(components.into()).is_err()
        {
            return;
        }
        if let Some(damage) = stack.damage_component() {
            renamed.set_damage(damage);
        }
        // One slot write keeps the original stack if the host refuses any part of it.
        let _ = player.set_inventory_slot(host, slot, Some(renamed));
    }
}
