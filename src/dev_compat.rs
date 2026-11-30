use mod_api::*;
use std::ops::ControlFlow;

/// Take an owned snapshot only at call sites that keep a name across a host write.
pub(crate) trait OwnedResourceId {
    fn owned_id(self) -> String;
}

impl<T: AsRef<str>> OwnedResourceId for Option<T> {
    fn owned_id(self) -> String {
        self.as_ref().map_or_else(String::new, |name| name.as_ref().to_owned())
    }
}

pub(crate) trait OwnedInventory {
    fn inventory_slots(self, host: &dyn Host) -> Option<Vec<(u32, ItemStack)>>;
}

impl OwnedInventory for PlayerRef {
    fn inventory_slots(self, host: &dyn Host) -> Option<Vec<(u32, ItemStack)>> {
        self.with_inventory(host, |items| {
            items.iter().map(|(slot, item)| item.project().map(|stack| (slot as u32, stack))).collect()
        }).flatten()
    }
}

pub(crate) trait OwnedEquipment {
    fn equipment(self, host: &dyn Host, slot: EquipmentSlot) -> Option<ItemStack>;
    fn hand_item(self, host: &dyn Host, hand: Hand) -> Option<ItemStack>;
}

impl OwnedEquipment for LivingRef {
    fn equipment(self, host: &dyn Host, slot: EquipmentSlot) -> Option<ItemStack> {
        self.with_equipment(host, slot, |item| item.project()).flatten()
    }
    fn hand_item(self, host: &dyn Host, hand: Hand) -> Option<ItemStack> {
        self.with_hand_item(host, hand, |item| item.project()).flatten()
    }
}

pub(crate) trait EntitySnapshot {
    fn entities_in(self, host: &dyn Host, min: [f64; 3], max: [f64; 3]) -> Option<Vec<EntityRef>>;
}

impl EntitySnapshot for LevelRef {
    fn entities_in(self, host: &dyn Host, min: [f64; 3], max: [f64; 3]) -> Option<Vec<EntityRef>> {
        let mut entities = Vec::new();
        self.visit_entities_in(host, min, max, &mut |entity| {
            entities.push(entity);
            ControlFlow::Continue(())
        }).ok()?;
        Some(entities)
    }
}

/// Travel tickets describe in-memory trips and should never keep a chunk loaded
/// after the server has restarted.
pub(crate) fn clear_travel_tickets(_: &mut dyn ServerHost, _: LevelRef, tickets: &mut dyn TicketValidation) {
    let players: Vec<_> = tickets.entity_tickets().keys().copied().collect();
    let blocks: Vec<_> = tickets.block_tickets().keys().copied().collect();
    for player in players {
        tickets.remove_entity_tickets(player);
    }
    for pos in blocks {
        tickets.remove_block_tickets(pos);
    }
}

pub(crate) fn block_in_tag(host: &dyn Host, block: BlockKey, tag: &str) -> Option<bool> {
    let key = host.tags().key(&Identifier::parse(tag).ok()?)?;
    host.tags().block_in_tag(block, key.typed())
}

pub(crate) fn block_shape(
    host: &dyn Host, level: LevelRef, state: BlockState, pos: [i32; 3], kind: BlockShapeKind,
) -> Option<Vec<[f64; 6]>> {
    let mut boxes = Vec::new();
    level.visit_block_shape(host, state, pos, kind, &mut |shape| {
        boxes.push(shape);
        ControlFlow::Continue(())
    })?;
    Some(boxes)
}
