use mod_api::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

pub const VIEW: &str = "strangely_charming:hive_menu_view";
pub const LEGACY_VIEW_KIND: &str = "minecraft:marker";

#[derive(Clone, Copy)]
struct Viewer {
    player: u128,
    window: i32,
    level: LevelRef,
    pos: [i32; 3],
    hive: BlockEntityRef,
    view: EntityRef,
}

thread_local! {
    static VIEWERS: RefCell<HashMap<u32, Viewer>> = RefCell::default();
    static PENDING: Cell<Option<(u128, [i32; 3], EntityRef)>> = const { Cell::new(None) };
}

fn in_reach(host: &dyn ServerHost, player: PlayerRef, viewer: Viewer) -> bool {
    if player.level(host) != Some(viewer.level) {
        return false;
    }
    let Some(position) = player.entity().position(host) else {
        return false;
    };
    // Use the ordinary container's four-block interaction buffer.
    let range = if player.game_mode(host) == Some(GameMode::Creative) {
        9.0
    } else {
        8.5
    };
    let distance_squared: f64 = viewer
        .pos
        .into_iter()
        .zip(position)
        .map(|(block, coordinate)| {
            let start = f64::from(block);
            (coordinate - coordinate.clamp(start, start + 1.0)).powi(2)
        })
        .sum();
    distance_squared < range * range
}

struct HarvestToolMenu;

#[mod_api::sunrise_part]
impl MenuPart for HarvestToolMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container == MenuContainer::Main && event.slot == 0 {
            event.may_place &= super::hive::is_harvest_item(host, event.stack.item());
        }
    }
}

pub(super) fn register(registrar: &mut dyn Registrar) {
    registrar.menu_part(super::hive::HIVE, HarvestToolMenu);
    // A blockless menu can bind a slot to ENTITY_ITEMS. This inert,
    // non-persistent holder lends it the actual hive attachment.
    registrar
        .declare_general_entity(
            "hive_menu_view",
            GeneralEntityCategory::Misc,
            0.0,
            0.0,
            None,
            GeneralSavePolicy::NoSave,
            false,
            false,
            None,
            0,
            i32::MAX,
            1,
            &[],
        )
        .expect("register ephemeral hive menu view");
    registrar.entity_capability(&ENTITY_ITEMS, VIEW, view_items);
    registrar.entity_capability(&ENTITY_ITEMS, LEGACY_VIEW_KIND, view_items);
}

fn view_items(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    (): (),
) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    let viewer = VIEWERS.with_borrow(|viewers| viewers.get(&entity.id()).copied())?;
    let player = host.player(viewer.player)?;
    (viewer.view == entity
        && in_reach(host, player, viewer)
        && host.block_entity(viewer.level, viewer.pos) == Some(viewer.hive))
    .then(|| Box::new(super::hive::tool_slot(viewer.pos, true)) as _)
}

pub fn is_view(id: u32) -> bool {
    VIEWERS.with_borrow(|viewers| viewers.contains_key(&id))
}

pub(super) fn tick(host: &mut dyn ServerHost, player: PlayerRef) {
    let viewer = VIEWERS.with_borrow(|viewers| {
        viewers
            .values()
            .find(|v| v.player == player.uuid())
            .copied()
    });
    if let Some(viewer) = viewer
        && (!in_reach(host, player, viewer)
            || host.block_entity(viewer.level, viewer.pos) != Some(viewer.hive))
    {
        if let Some(menu) = player.container_menu(host) { menu.close_container(host); }
    }
}

pub fn request_open(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], view: EntityRef) {
    if let Some((_, _, replaced)) = PENDING.replace(Some((player.uuid(), pos, view))) {
        replaced.discard(host);
    }
}

pub fn finish_open(host: &mut dyn ServerHost) {
    let Some((uuid, pos, view)) = PENDING.take() else {
        return;
    };
    // The use turn has ended and the server can resolve the real menu
    // and inventory handles for this player.
    if !host
        .player(uuid)
        .is_some_and(|player| open(host, player, pos, view))
    {
        view.discard(host);
    }
}

fn open(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3], view: EntityRef) -> bool {
    let Some(level) = player.level(host) else {
        return false;
    };
    if level
        .block(host, pos)
        .map(|block| block.id(host).owned_id())
        .as_deref()
        != Some(super::hive::HIVE)
    {
        return false;
    }
    let Some(hive) = host.block_entity(level, pos) else {
        return false;
    };
    let Some(menu) = host
        .menu_keys()
        .into_iter()
        .find(|key| key.id(host).owned_id() == super::hive::HIVE)
    else {
        return false;
    };
    let mut open = ModMenuOpen::new(menu, Text::literal("Auto-harvest Beehive"));
    open.pos = Some(pos);
    let Ok(Some(menu)) = player.open_mod_menu(host, open) else {
        return false;
    };
    let Some(window) = menu.container_id(host) else { return false; };
    VIEWERS.with_borrow_mut(|viewers| {
        viewers.insert(
            view.id(),
            Viewer {
                player: player.uuid(),
                window,
                level,
                pos,
                hive,
                view,
            },
        )
    });
    if menu
        .back_slots(
            host,
            vec![MenuSlotPlace::EntityItems {
                entity: view,
                slot: 0,
            }],
        )
        .is_err()
    {
        VIEWERS.with_borrow_mut(|viewers| viewers.remove(&view.id()));
        if let Some(menu) = player.container_menu(host) { menu.close_container(host); }
        return false;
    }
    true
}

pub fn close(host: &mut dyn ServerHost, player: u128, window: i32) {
    let view = VIEWERS.with_borrow_mut(|viewers| {
        let id = viewers
            .values()
            .find(|v| v.player == player && v.window == window)?
            .view
            .id();
        viewers.remove(&id).map(|viewer| viewer.view)
    });
    if let Some(view) = view {
        view.discard(host);
    }
}

pub fn viewers(level: LevelRef, pos: [i32; 3]) -> Vec<(u128, i32)> {
    VIEWERS.with_borrow(|viewers| {
        viewers
            .values()
            .filter(|v| v.level == level && v.pos == pos)
            .map(|v| (v.player, v.window))
            .collect()
    })
}

use crate::dev_compat::{OwnedResourceId as _};
