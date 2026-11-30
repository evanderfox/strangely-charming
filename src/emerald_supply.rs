//! The Enlightenment Emerald trade offered by wandering traders.
use mod_api::*;

const GEM: &str = "strangely_charming:enlightenment_emerald";

fn stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, count)
}

pub fn offer(host: &mut dyn ServerHost, entity: EntityRef) {
    if !entity
        .kind(host)
        .is_some_and(|kind| kind.id(host).owned_id() == "minecraft:wandering_trader")
    {
        return;
    }
    let Some(merchant) = host.merchant(entity) else {
        return;
    };
    if merchant.offers(host).is_some_and(|offers| {
        offers
            .iter()
            .any(|offer| offer.result.item().id(host).owned_id() == GEM)
    }) {
        return;
    }
    let (Some(price), Some(gem)) = (stack(host, "minecraft:emerald", 3), stack(host, GEM, 1))
    else {
        return;
    };
    let _ = merchant.add_offer(
        host,
        MerchantOffer::new(ItemCost::new(price), None, gem, 4, 0, 0.0),
    );
}

use crate::dev_compat::{OwnedResourceId as _};
