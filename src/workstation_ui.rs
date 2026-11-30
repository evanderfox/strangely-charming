use mod_api::*;

pub fn screen(slots: &[[f32; 2]], height: f32) -> MenuScreenLayout {
    MenuScreenLayout {
        width: 176.,
        height,
        slots: slots
            .iter()
            .map(|&position| {
                Some(ScreenSlot {
                    position,
                    no_item_icon: None,
                })
            })
            .collect(),
        inventory_y: height - 82.,
        inventory_x: 8.,
        ..Default::default()
    }
}

pub fn item(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, count)
}

pub fn draw_stack(draw: &mut dyn DrawContext, stack: &ItemStack, x: f32, y: f32) {
    draw.item_stack(stack, [x, y], 16.);
    if stack.count() > 1 {
        let count = stack.count().to_string();
        draw.text(&count, [x + 17. - draw.text_width(&count), y + 9.], u32::MAX, true);
    }
}

pub fn reject_if_busy(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], id: &str, message: &str) -> bool {
    let Some(level) = player.level(host) else { return false };
    if !level.block(host, pos).is_some_and(|block| block.id(host).owned_id() == id) { return false; }
    let busy = host.players().server_players().into_iter().any(|other| {
        other.uuid() != player.uuid() && other.dimension(host) == player.dimension(host)
            && other.container_menu(host).is_some_and(|menu| {
                matches!(menu.slot_backing(host, 0), Some(MenuSlotBacking::BlockEntity { pos: at, .. }) if at == pos)
            })
    });
    if busy { player.action_bar(host, Text::literal(message)); }
    busy
}

pub fn refund(host: &mut dyn ServerHost, event: &PlayerContainerCloseEvent<'_>, slots: &[u32]) {
    let player = event.player;
    let (Some(level), Some(pos)) = (player.level(host), event.pos) else { return };
    let Some(entity) = host.block_entity(level, pos) else { return };
    let _: Result<(), TransactionError<()>> = host.transaction(|host, tx| {
        for &slot in slots {
            let Some(item) = entity.item_slot(host, slot).ok().flatten() else { continue };
            if !entity.set_item_slot(host, tx, slot, None).map_err(|_| ())? { return Err(()); }
            if let Some(remainder) = player.give_stack(host, item).map_err(|_| ())? {
                let [x,y,z] = player.entity().position(host).ok_or(())?;
                level.spawn_item_with_motion(host, x, y, z, remainder, [0.; 3], 0)
                    .map_err(|_| ())?.ok_or(())?;
            }
        }
        Ok(())
    });
}


// Preserve the original 12-texel corners at 2 texels per GUI pixel.
pub const TOOLTIP_CORNER: f32 = 6.0;

pub fn tooltip_margin(gui_scale: f32) -> f32 {
    // The straight edge is two GUI pixels wide. Leave 20 physical pixels inside it.
    (20.0 / gui_scale + 2.0).max(TOOLTIP_CORNER)
}

pub fn has_fixed_tooltip(style: &Identifier) -> bool {
    style.namespace() == "strangely_charming"
        && (style.path().starts_with("legendary_") || style.path().starts_with("totem_of_")
            || super::writing_desk::is_frame(style.path()))
}

use crate::dev_compat::{OwnedResourceId as _};
