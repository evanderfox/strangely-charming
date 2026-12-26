mod dev_compat;
pub mod desk_block_data;
pub mod ears_format;
pub mod ears_skin;
pub mod ambience_hud;
mod arena;
mod atmosphere;
mod harp_statue;
mod harp_statue_parts;
mod briar_rituals;
mod canvas;
mod castle;
mod charm_legacy;
mod city;
mod city_collapse;
mod city_fire;
mod city_scene;
mod config;
mod trade_protection;
pub mod creative_catalog;
mod retired_content;
mod dead_oak;
mod dens;
mod destinations;
mod dungeons;
mod dungeon_bosses;
mod charmonium_music;
mod encounters;
mod roof_jumper;
mod emerald_supply;
mod enchantments;
mod book_covers;
mod expeditions;
mod experimentation;
mod rune_circle;
mod capstone_label;
mod ancient_columns;
mod status_text;
mod gates;
mod gateway;
mod rune_landing;
mod hoodoos;
mod inscription;
mod islands;
pub mod journal;
pub mod journal_photo;
mod journal_feedback;
mod onboarding;
mod navigation;
mod rune_routes;
pub mod route_worker;
mod journal_guide;
mod journal_inscription;
mod journal_store;
pub mod gazetteer_map;
mod frame_builder;
mod grand_frame;
mod journal_sprites;
mod kobolds;
mod labyrinth;
mod labyrinth_names;
mod landmarks;
mod legendary;
mod totems;
pub use enchantments::ice_aspect_snow_key;
pub use totems::{memorial as totem_memorial, shielding_tick_active, snapshot_gear_death};
mod legendary_names;
mod legendary_resources;
mod loremaster;
mod workstations;
pub mod graves;
mod kiln_station;
pub mod table_saw;
pub mod workstation_ui;
pub mod writing_desk;
mod desk_treasures;
pub mod item_links;
mod lost_city_rules;
pub mod mechanics;
mod mines;
mod plants;
pub mod portable;
mod portal_visuals;
mod progression;
mod item_id_migration;
mod quick_harvest;
mod quiet_unlock;
mod regions;
mod restoration;
mod rooms;
mod rosewater;
mod rubble;
pub use rubble::column_options as burning_rubble_options;
mod rune_hud;
mod admin_commands;
pub mod fullbright;
mod legacy_items;
mod legacy_tools;
mod runic_sites;
mod scenery;
mod sewers;
mod ships;
mod showcase;
mod storm;
mod strange_water_mud;
mod terrain;
mod temple_exit;
mod ashlar_brazier;
pub mod moonstone;
mod treasure;
mod outerlands_combat;
mod outerlands_cache;
mod trees;
mod tumbleweeds;
mod wildlife;
mod wind;
mod world;
mod moonhollow_quartz;
mod redstone_placement;
mod village;
mod underground;
mod temple_masonry;
mod stock_outerlands_travel;
use mod_api::*;
use std::sync::OnceLock;
pub const CYCLOPS_SCALE: f32 = 1.25;
const LEVEL: &str = "strangely_charming:outerlands";
#[derive(Default)]
pub struct BriarFields {
    atmosphere: atmosphere::Atmosphere,
    village: village::VillageAmbience,
    underground: underground::Ambience,
    bat_echoes: charm_legacy::Echoes,
    wind: wind::Wind,
    alerts: kobolds::Alerts,
    fires: city_fire::Fires,
    rubble: rubble::Generated,
    wet_soil: strange_water_mud::WetSoil,
    arenas: arena::Arenas,
    strength: OnceLock<EffectKey>,
    regeneration: OnceLock<EffectKey>,
    impacts: gates::Impacts,
    caches: OnceLock<Vec<(landmarks::Kind, landmarks::Pos)>>,
    stinky: OnceLock<EffectKey>,
    leaves: OnceLock<BlockKey>,
    seeds: OnceLock<ItemKey>,
    runebreaker: OnceLock<ItemKey>,
}
fn tell(host: &mut dyn ServerHost, text: &str) {
    let _ = host.commands().feedback(Text::literal(text), false);
}
fn travel(host: &mut dyn ServerHost, player: PlayerRef, mode: &str) {
    let (Some(name), Some(dim), Some([x, y, z]), Some(root)) = (
        player.name(&*host).map(str::to_owned),
        player.dimension(&*host),
        player.entity().position(&*host),
        host.world_dir(),
    ) else {
        return;
    };
    let dir = root.join("strangely_charming/outerlands/returns");
    let path = dir.join(format!("{:032x}.txt", player.uuid()));
    let dim = dim.to_string();
    let target = match mode {
        "enter" | "temple" | "circle" => {
            if dim != LEVEL {
                if std::fs::create_dir_all(&dir).is_err()
                    || std::fs::write(path.with_extension("tmp"), format!("{dim} {x} {y} {z}"))
                        .and_then(|_| std::fs::rename(path.with_extension("tmp"), &path))
                        .is_err()
                {
                    tell(host, "Could not save your return point.");
                    return;
                }
            }
            if mode == "circle"
                && dim == LEVEL
                && regions::at(
                    player
                        .level(&*host)
                        .and_then(|l| l.seed(&*host))
                        .unwrap_or(0),
                    x as i32,
                    z as i32,
                ) == 4
            {
                tell(host, "Roseveil has no rune circles.");
                return;
            }
            if mode == "enter" {
                format!("{LEVEL} run tp {name} 8.5 61 8.5")
            } else {
                let [a, b, c] = if mode == "circle" {
                    player
                        .level(&*host)
                        .filter(|l| l.dimension_id() == LEVEL)
                        .and_then(|l| {
                            runic_sites::nearest(l.seed(&*host).unwrap_or(0), x as i32, z as i32)
                        })
                        .unwrap_or(terrain::FIRST_CIRCLE)
                } else {
                    terrain::SANCTUM
                };
                format!("{LEVEL} run tp {name} {a} {b} {c}")
            }
        }
        "return" => {
            if dim != LEVEL {
                tell(host, "You are not in the Outerlands.");
                return;
            }
            let Ok(s) = std::fs::read_to_string(&path) else {
                tell(
                    host,
                    "No saved return point. Use /execute in minecraft:overworld run tp @s 0 120 0.",
                );
                return;
            };
            let f: Vec<_> = s.split_whitespace().collect();
            if f.len() != 4
                || !f[0]
                    .bytes()
                    .all(|v| v.is_ascii_lowercase() || v.is_ascii_digit() || b":/_.-".contains(&v))
                || !f[1..]
                    .iter()
                    .all(|v| v.parse::<f64>().is_ok_and(|x| x.is_finite()))
            {
                tell(host, "Unreadable return point.");
                return;
            }
            format!("{} run tp {name} {} {} {}", f[0], f[1], f[2], f[3])
        }
        _ => return,
    };
    host.commands().run_command(&format!("execute in {target}"));
}
fn can_dig(h: &mut dyn ServerHost, pos: [i32; 3]) -> Flow {
    let Some(p) = h.players().acting_player() else {
        return Flow::Continue;
    };
    let id = p
        .level(&*h)
        .and_then(|l| l.block(&*h, pos))
        .map(|key| key.id(&*h).owned_id());
    if let Some(level) = p.level(h) {
        if id.as_deref().is_some_and(harp_statue::is_wizard) {
            if h.living(p.entity()).and_then(|living| living.hand_item(h, Hand::Main))
                .is_some_and(|stack| stack.item().id(h).owned_id() == "strangely_charming:runebreaker")
            {
                harp_statue::shatter_wizard(h, level, pos);
            }
            return Flow::Cancel;
        }
        if dungeon_bosses::protection(h, level, pos) {
            return Flow::Cancel;
        }
    }
    let protected_rune = p.game_mode(&*h) != Some(GameMode::Creative)
        && id.as_deref().is_some_and(|id| {
            inscription::is_carved(id)
                || id.starts_with("strangely_charming:runestone_")
        });
    if p.game_mode(&*h) != Some(GameMode::Creative)
        && p.level(&*h).is_some_and(|l| !labyrinth::can_break(h, l, pos))
    {
        return Flow::Cancel;
    }
    if protected_rune
        && !h
            .living(p.entity())
            .and_then(|a| a.hand_item(&*h, Hand::Main))
            .is_some_and(|s| s.item().id(&*h).owned_id() == "strangely_charming:runebreaker")
    {
        experimentation::warn(h, p);
        return Flow::Cancel;
    }
    Flow::Continue
}
#[mod_api::sunrise_mod]
impl Hooks for BriarFields {
    fn server_about_to_start(&self, h: &mut dyn ServerHost, _: &mut ServerAboutToStartEvent) {
        progression::reset();
        onboarding::reset();
        outerlands_cache::reset();
        writing_desk::reset();
        table_saw::reset();
        graves::reset();
        item_links::reset();
        moonstone::reset();
        labyrinth::reset();
        dungeons::reset();
        self.rubble.clear();
        legendary::reset();
        enchantments::reset();
        self.bat_echoes.reset();
        totems::reset();
        destinations::reset();
        route_worker::reset();
        gateway::reset();
        temple_exit::reset();
        harp_statue::reset();
        gates::reset();
        experimentation::reset();
        restoration::reset();
        portal_visuals::reset();
        portable::reset_view();
    }
    fn server_stopping(&self, _: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        loremaster::tracking::stop();
    }
    fn server_started(&self, h: &mut dyn ServerHost, _: &mut ServerStartedEvent) {
        loremaster::reset();
        loremaster::tracking::start(h);
        legendary::prepare(h);
        graves::load(h);
        dungeons::started(h);
    }
    fn player_teleported(&self, h: &mut dyn ServerHost, e: &mut PlayerTeleportedEvent<'_>) {
        totems::returned(h, e);
    }
    fn player_logged_out(&self, h: &mut dyn ServerHost, e: &mut PlayerLoggedOutEvent<'_>) {
        gateway::disconnected(h, e.player);
        totems::logout(h, e.player);
        labyrinth::disconnected(h, e.player);
        portal_visuals::disconnected(e.player);
        inscription::cancel(e.player);
        plants::forget_player(e.player);
        loremaster::reject(e.player);
        loremaster::tracking::logout(e.player);
        writing_desk::logout(e.player);
        table_saw::logout(e.player);
    }
    fn living_change_target(&self,h:&dyn Host,e:&mut LivingChangeTargetEvent<'_>)->Flow {
        mechanics::living_change_target(h, e);
        moonstone::change_target(h, e);
        let kobold=|entity:EntityRef|entity.kind(h).is_some_and(|k|k.id(h).owned_id().starts_with("strangely_charming:kobold_"));
        if kobold(e.mob.entity()) && e.new_target.is_some_and(|target|kobold(target.entity())) {
            *e.new_target=None;
        }
        Flow::Continue
    }
    fn interaction_key_mapping_triggered(&self,h:&mut dyn ClientHost,e:&mut InteractionKeyMappingTriggeredEvent)->Flow{frame_builder::input(h,e)}
    fn item_expire(&self, h: &mut dyn ServerHost, e: &mut ItemExpireEvent) {
        totems::expires(h, e);
        if e.item.with_stack(h, |view| {
            item_id_migration::canonical(&view.item().id(h).owned_id()) == "strangely_charming:strangely_charming_journal"
                && view.project().is_some_and(|stack| journal_store::has_book_data(&stack))
        }).unwrap_or(false) {
            e.extra_life = 32766;
        }
    }
    fn toast_add(&self, _: &dyn ClientHost, e: &mut ToastAddEvent<'_>) -> Flow {
        quiet_unlock::toast(e)
    }

    fn add_pack_finders(
        &self,
        _: &mut dyn PackDiscoveryContext,
        event: &mut AddPackFindersEvent<'_>,
    ) {
        let kind = event.packs.pack_type();
        let directory = match kind {
            PackType::ClientResources => "resourcepacks",
            PackType::ServerData => "datapacks",
            _ => return,
        };
        let mut pack = PackRegistration::new(
            Identifier::parse(&format!(
                "strangely_charming:assets/strangely_charming/{directory}/paintings"
            ))
            .expect("owned painting pack"),
            kind,
            Text::literal("Strangely Charming Paintings"),
        );
        pack.always_active = true;
        pack.hidden = true;
        pack.position = PackPosition::Bottom;
        event.packs.add_pack_finders(pack).expect("bundled painting pack");
    }

    fn register_color_resolvers(&self, _: &RegistrationContext, e: &mut RegisterColorResolversEvent<'_>) {
        atmosphere::resolvers(e);
    }
    fn register_block_tint_sources(&self, _: &RegistrationContext, e: &mut RegisterBlockTintSourcesEvent<'_>) {
        atmosphere::tints(e);
    }
    fn build_creative_mode_tab_contents(&self, side: HostSide, e: &mut BuildCreativeModeTabContentsEvent<'_>) {
        creative_catalog::edit(side, e);
    }
    fn render_tooltip_texture(&self, h: &dyn ClientHost, e: &mut RenderTooltipTextureEvent<'_>) {
        legendary::tooltip(h, e);
        writing_desk::tooltip(e);
    }
    fn item_tooltip(&self, h: &dyn ClientHost, e: &mut ItemTooltipEvent<'_>) {
        if desk_treasures::tooltip(h, e) { return; }
        journal::tooltip(h, e);
        totems::tooltip(h, e);
        journal::wrap_tooltip(h, e);
    }
    fn render_gui_post(&self, h: &dyn ClientHost, e: &mut RenderGuiPostEvent<'_>) {
        rune_hud::draw(h, e);
        portable::draw(h, e);
        navigation::draw(h, e.draw);
        journal_feedback::draw(h, e.draw);
        journal::hud(h, e);
        journal::quest_hud(h, e);
        inscription::hud(h, e);
        if h.hud_mode() == HudMode::AllVisible && h.mod_screen().is_none() {
            let y = e.draw.size()[1] * 0.76;
            status_text::notice(e.draw, y);
        }
        frame_builder::hud(h,e);
    }
    fn submit_custom_geometry(&self, h: &dyn ClientHost, e: &mut SubmitCustomGeometryEvent<'_>) {
        journal::overlay(h, e);
        inscription::draw(h, e);
        frame_builder::draw(h,e);
        portal_visuals::draw(h, e);
    }
    fn container_loot_filled(&self, h: &dyn LevelHost, e: &mut ContainerLootFilledEvent<'_, '_>) {
        legendary::fill(h, e);
        loremaster::tracking::loot_filled(e.context);
    }
    fn grindstone_place(&self, h: &mut dyn ServerHost, e: &mut GrindstonePlaceEvent<'_>) -> Flow {
        legacy_items::grindstone(h, e);
        Flow::Continue
    }
    fn item_consumption_teleport(&self, h: &mut dyn ServerHost, e: &mut ItemConsumptionTeleportEvent<'_>) -> Flow {
        legacy_items::chorus_destination(h, e);
        Flow::Continue
    }
    fn anvil_update(&self, side: HostSide, e: &mut AnvilUpdateEvent<'_>) -> Flow {
        totems::anvil(side, e)
    }
    fn loot_table_load(&self, _: &dyn DataLoadContext, e: &mut LootTableLoadEvent<'_>) {
        treasure::extend(e);
        desk_treasures::loot(e);
        loremaster::extend_loot(e);
        totems::end_city(e);
        treasure::end_city_moonstone(e);
    }
    fn register_enchantment_effects(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterEnchantmentEffectsEvent<'_>,
    ) {
        enchantments::register_effects(event.effects);
    }
    fn register_villager_professions(
        &self,
        _: &RegistrationContext,
        e: &mut RegisterVillagerProfessionsEvent<'_>,
    ) {
        loremaster::register(e);
        workstations::register(e);
    }
    fn screen_init_post(&self, _: &dyn ClientHost, e: &mut ScreenInitPostEvent<'_>) {
        capstone_label::mount(e.screen, e.widgets);
    }

    fn screen_render_post(&self, h: &dyn ClientHost, e: &mut ScreenRenderPostEvent<'_>) {
        capstone_label::draw(h, e);
        journal::draw(h, e);
        journal::draw_notice(h, e);
    }
    fn screen_mouse_button_pressed_pre(
        &self,
        h: & dyn ClientHost,
        e: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if legacy_tools::inventory_mouse(h, e) == Flow::Cancel { return Flow::Cancel; }
        if writing_desk::press(h, e) == Flow::Cancel { return Flow::Cancel; }
        journal::click(h, e)
    }
    fn screen_mouse_scrolled_pre(&self,h:& dyn ClientHost,e:&mut ScreenMouseScrolledPreEvent<'_>)->Flow {
        if table_saw::scroll(h, e) == Flow::Cancel { return Flow::Cancel; }
        journal::wheel(h,e)
    }
    fn screen_mouse_dragged_pre(&self, h: & dyn ClientHost, e: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if writing_desk::drag(e) == Flow::Cancel { return Flow::Cancel; }
        if table_saw::drag(h, e) == Flow::Cancel { return Flow::Cancel; }
        journal::drag(h, e)
    }
    fn screen_mouse_button_released_pre(&self, _: & dyn ClientHost, e: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        writing_desk::release(e);
        table_saw::release(e);
        journal::release(e);
        Flow::Continue
    }
    fn screen_char_typed_pre(
        &self,
        h: & dyn ClientHost,
        e: &mut ScreenCharTypedPreEvent<'_>,
    ) -> Flow {
        if writing_desk::character(e) == Flow::Cancel { return Flow::Cancel; }
        journal::character(h, e)
    }
    fn screen_key_pressed_pre(
        &self,
        h: & dyn ClientHost,
        e: &mut ScreenKeyPressedPreEvent<'_>,
    ) -> Flow {
        if legacy_tools::inventory_key(h, e) == Flow::Cancel { return Flow::Cancel; }
        if writing_desk::key(h, e) == Flow::Cancel { return Flow::Cancel; }
        journal::key(h, e)
    }
    fn player_logged_in(&self, h: &mut dyn ServerHost, e: &mut PlayerLoggedInEvent<'_>) {
        if let Some(p) = h.player(e.player) {
            if let Some(data) = progression::read(h, p) {
                progression::save(h, p, &data);
                if data.journal_tutorial_complete {
                    onboarding::tutorial_finished(h, p);
                }
            }
            gateway::reconnect_grave(h, p);
            progression::sync(h, p, false);
        }
    }
    fn item_crafted(&self, h: &mut dyn ServerHost, e: &mut ItemCraftedEvent<'_>) {
        if let Some(player) = h.player(e.player) {
            loremaster::tracking::crafted(h, player, e.stack);
        }
    }
    fn item_fished(&self, h: &mut dyn ServerHost, e: &mut ItemFishedEvent<'_, '_>) -> Flow {
        if let Some(p) = h.player(e.player) { loremaster::tracking::fish(h, p, &e.drops.iter().collect::<Vec<_>>()); }
        Flow::Continue
    }
    fn player_stat_award(&self, h: &mut dyn ServerHost, e: &mut PlayerStatAwardEvent<'_>) -> Flow {
        if let Some(p) = h.player(e.player) {
            loremaster::tracking::stat(h, p, e.stat_type, e.stat, e.value.max(0) as u32);
        }
        Flow::Continue
    }
    fn loot_drops(&self, h: &mut dyn ServerHost, e: &mut LootDropsEvent<'_, '_>) {
        loremaster::tracking::loot_drops(h, e.context, &e.drops.iter().collect::<Vec<_>>());

    }
    fn baby_entity_spawn(&self, h: &mut dyn ServerHost, e: &mut BabyEntitySpawnEvent<'_>) -> Flow {
        if let Some(p) = e.player.and_then(|id| h.player(id))
            && loremaster::active(h, p, "spring_lambs").is_some()
            && h.entity(e.parent).and_then(|m| m.kind(h)).is_some_and(|k| k.id(h).owned_id() == "minecraft:sheep")
            && h.entity(e.partner).and_then(|m| m.kind(h)).is_some_and(|k| k.id(h).owned_id() == "minecraft:sheep")
        {
            loremaster::tracking::breed_intent(e.parent, p.uuid());
        }
        Flow::Continue
    }
    fn entity_breed(&self, h: &mut dyn ServerHost, e: &mut EntityBreedEvent) {
        loremaster::tracking::bred(h, e.parent, e.child);
    }
    fn furnace_smelt(&self, h: &mut dyn ServerHost, e: &mut FurnaceSmeltEvent<'_>) {
        loremaster::tracking::smelt(h, e.pos, e.item, e.result);
    }
    fn item_smelted(&self, side: HostSide<'_>, e: &mut ItemSmeltedEvent<'_>) {
        if let HostSide::Server(h) = side {
            let key = e.stack.item().id(h).owned_id();
            loremaster::tracking::smelted(h, e.player, &key, e.amount_removed);
        }
    }
    fn fill_bucket(&self, h: &mut dyn ServerHost, e: &mut FillBucketEvent<'_>) -> Flow {
        if e.stack.item().id(h).owned_id() == "minecraft:bucket" && let Some(p) = h.players().acting_player() {
            loremaster::tracking::bucket_before(h, p, e.pos);
        }
        Flow::Continue
    }
    fn player_set_spawn(&self, h: &mut dyn ServerHost, e: &mut PlayerSetSpawnEvent<'_>) -> Flow {
        if e.dimension == LEVEL { return Flow::Cancel; }
        if let Some(pos) = e.pos && !e.forced
            && let Some(p) = h.player(e.player)
            && loremaster::active(h, p, "bed_before_dark").is_some()
        {
            loremaster::tracking::spawn_intent(p.uuid(), e.dimension, pos);
        }
        Flow::Continue
    }
    fn player_edit_book(&self, h: &mut dyn ServerHost, e: &mut PlayerEditBookEvent<'_>) -> Flow {
        if e.signing && let Some(p) = h.player(e.player) {
            loremaster::tracking::signing(h, p);
        }
        Flow::Continue
    }
    fn player_container_open(&self, h: &mut dyn ServerHost, e: &mut PlayerContainerOpenEvent<'_>) {
        loremaster::tracking::furnace_opened(e.player, e.menu_type, e.pos);
        if let Some(p) = h.player(e.player) {
            loremaster::tracking::open_container(h, p, e.dimension, e.pos);
            kiln_station::opened(h, e);
            writing_desk::opened(h, e);
        }
    }
    fn living_entity_use_item_finish(&self, side: HostSide, e: &mut LivingEntityUseItemFinishEvent<'_>) {
        if let HostSide::Server(h) = side
            && e.stack.item().id(h).owned_id() == "strangely_charming:red_fruit"
            && let Some(p) = h.players().server_players().into_iter().find(|p| Some(p.entity().id() as i32) == e.entity)
        {
            loremaster::tracking::ate_fruit(h, p);
        }
    }
    fn vanilla_game_event(&self, h: &mut dyn ServerHost, e: &mut VanillaGameEventEvent<'_>) -> Flow {
        if let Some(id) = e.cause
            && let Some(p) = h.players().server_players().into_iter().find(|p| p.entity().id() == id)
        {
            let pos = e.pos.map(|value| value.floor() as i32);
            if e.event == "minecraft:block_place" && (loremaster::active(h, p, "bed_before_dark").is_some()
                || loremaster::active(h, p, "lamp_in_the_wreckage").is_some())
            {
                loremaster::tracking::placement_intent(p.uuid(), pos);
            }
            loremaster::tracking::game_event(h, p, e.event, pos);
        }
        Flow::Continue
    }
    fn living_death(&self, h: &mut dyn ServerHost, e: &mut LivingDeathEvent<'_>) -> Flow {
        if legacy_tools::tote(h, e) { return Flow::Cancel; }
        if e.source.causing > 0
            && let Some(p) = h.players().server_players().into_iter().find(|p| p.entity().id() == e.source.causing as u32)
        {
            loremaster::tracking::death_intent(e.entity as u32, p.uuid());
        }
        Flow::Continue
    }
    fn entity_interact(
        &self,
        side: HostSide,
        e: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        if let HostSide::Server(h) = side {
            if let (Some(p), Some(ent)) = (h.players().acting_player(), h.entity(e.entity as u32)) {
                emerald_supply::offer(h, ent);
                if ent.kind(h).is_some_and(|kind| kind.id(h).owned_id() == "minecraft:chest_minecart") {
                    loremaster::tracking::cart_interaction(p, ent);
                }
                if e.stack.is_some_and(|stack| {
                    charm_legacy::capture(h, p, e.hand, stack, ent)
                        || self.bat_echoes.release(h, p, e.hand, stack)
                        || enchantments::use_item(h, p, e.hand, stack)
                })
                    || loremaster::interact(h, p, ent, e.hand, e.stack)
                {
                    return Some(InteractionResult::Success);
                }
            }
        }
        None
    }
    fn block_changed(&self, _: &dyn LevelHost, event: &mut BlockChangedEvent) {
        moonstone::changed(event);
    }
    fn chunk_unload(&self, _: &mut dyn ServerHost, event: &mut ChunkUnloadEvent<'_>) {
        moonstone::unload(event);
        outerlands_cache::unload(event);
    }
    fn level_tick_pre(&self, host: HostSide<'_>, event: &mut LevelTickPreEvent) {
        if let HostSide::Server(host) = host { moonstone::tick(host, event.level); }
    }
    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            kiln_station::sync_light(host, event.level);
            self.village.update(host, event.level);
            underground::update(host, event.level);
        }
    }
    fn chunk_load(&self, h: &mut dyn ServerHost, e: &mut ChunkLoadEvent<'_>) {
        moonstone::load(e);
        self.rubble.loaded(h, e);
        outerlands_cache::load(e);
    }
    fn block_entity_type_add_blocks(
        &self,
        _: &RegistrationContext,
        e: &mut BlockEntityTypeAddBlocksEvent<'_>,
    ) {
        rubble::campfire(e);
        mechanics::hive::add_blocks(e);
    }
    fn player_destroyed_block(&self, side: HostSide<'_>, e: &mut PlayerDestroyedBlockEvent) {
        if let HostSide::Server(host) = side {
            portable::destroyed(host, e);
        }
    }
    fn player_tick_pre(&self, side: HostSide, e: &mut PlayerTickPreEvent) {
        if let HostSide::Server(h) = side {
            portable::flight_begin(h, e.player);
            totems::shield_begin(h, e.player);
        }
    }
    fn player_tick_post(&self, side: HostSide, e: &mut PlayerTickPostEvent) {
        if let HostSide::Server(h) = side {
            portable::flight_end(h, e.player);
            totems::shield_end(h, e.player);
            mechanics::player_tick_post(h, e.player);
            inscription::player_tick(h, e.player);
            plants::player_thorns(h, e.player);
        }
    }
    fn render_player_pre(&self, _: &dyn ClientHost, _: &mut RenderPlayerPreEvent<'_>) -> Flow {
        // The player visibility mixin runs in this subscribed render pass.
        Flow::Continue
    }
    fn consume_effect(&self, host: &mut dyn ServerHost, event: &mut ConsumeEffectEvent<'_>) {
        mechanics::consume_effect(host, event);
    }
    fn trade_with_villager(
        &self, host: &mut dyn ServerHost, event: &mut TradeWithVillagerEvent<'_>,
    ) {
        trade_protection::traded(host, event);
    }
    fn living_incoming_damage(
        &self,
        h: &mut dyn HitHost,
        e: &mut LivingIncomingDamageEvent<'_>,
    ) -> Flow {
        if moonstone::cancel_contact(e) || trade_protection::protects(h, e) {
            return Flow::Cancel;
        }
        portable::wind_wall_damage(e);
        portable::skeleton_damage(h, e);
        enchantments::incoming(e);
        totems::shield_hit(h, e)
    }
    fn living_damage_post(&self, _: &mut dyn HitHost, e: &mut LivingDamagePostEvent<'_>) {
        portable::briar_contact(e);
        self.alerts.hit(e);
        enchantments::hit(e);
    }
    fn explosion_detonate(&self, h: &mut dyn ServerHost, e: &mut ExplosionDetonateEvent<'_>) {
        if let Some(level) = h.level(e.dimension) {
            e.blocks.retain(|&pos| level.block(h, pos).is_none_or(|block|
                block.id(h).owned_id() != "strangely_charming:rune_iron_block"));
        }
        harp_statue::explosion(h, e);
        self.fires.observe(h, e);
        labyrinth::protect_blast(h, e);
    }

    fn render_hand(&self, _: &dyn ClientHost, _: &mut RenderHandEvent<'_, '_>) -> Flow {
        if journal_photo::capturing_frame() { Flow::Cancel } else { Flow::Continue }
    }

    fn block_highlight(&self, _: &dyn ClientHost, _: &mut BlockHighlightEvent) -> Flow {
        if journal_photo::capturing_frame() { Flow::Cancel } else { Flow::Continue }
    }

    fn render_frame_post(&self, _: &mut dyn ClientHost, _: &mut RenderFramePostEvent) {
        journal_photo::after_frame();
    }

    fn client_level_unload(&self, h: &mut dyn ClientHost, _: &mut ClientLevelUnloadEvent) {
        journal_photo::reset(h);
        self.underground.reset(h);
        charmonium_music::reset(h);
    }

    fn client_tick_post(&self, h: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        journal_photo::tick(h);
        fullbright::tick(h);
        legacy_tools::tick(h);
        self.village.tick(h);
        writing_desk::client_tick(h);
        item_links::tick(h);
        moonstone::client_tick(h);
        let underground = underground::current(h);
        self.underground.tick(h, underground);
        self.wind.tick(h, underground);
        self.atmosphere.tick(h, underground);
        portal_visuals::tick(h);
        self.bat_echoes.remember_client_colors(h);
        journal::tick(h);
        capstone_label::tick(h);
        navigation::tick(h);
        frame_builder::client_tick(h);
        rune_hud::tick(h);
        journal_feedback::tick(h);
    }
    fn compute_fov_modifier(&self, h: &dyn ClientHost, e: &mut ComputeFovModifierEvent) {
        portable::fov(h, e);
    }
    fn play_sound(&self, _: &mut dyn ClientHost, e: &mut PlaySoundEvent<'_>) {
        if e.sound.as_ref().is_some_and(|sound| !config::charmonium_sound_enabled(&sound.identifier)) {
            *e.sound = None;
        }
    }
    fn music(&self, h: &dyn ClientHost, e: &mut MusicEvent<'_>) {
        charmonium_music::music(h, e);
    }
    fn register_render_pipelines(&self, _: &RegistrationContext, e: &mut RegisterRenderPipelinesEvent<'_>) {
        portal_visuals::register(e);
    }
    fn client_setup(&self, h: &mut dyn ClientSetupContext, _: &mut ClientSetupEvent) {
        portal_visuals::setup(h);
    }
    fn client_resources_reloaded(&self, h: &dyn ClientReloadHost, _: &mut ClientResourcesReloadedEvent) {
        portal_visuals::setup(h);
    }
    fn register_particle_providers(&self, _: &RegistrationContext, e: &mut RegisterParticleProvidersEvent<'_>) {
        atmosphere::particles(e);
        rubble::particles(e);
    }
    fn register_particle_groups(&self, _: &RegistrationContext, e: &mut RegisterParticleGroupsEvent<'_>) {
        e.register(Identifier::parse("strangely_charming:city_smoke_cutout").unwrap(), rubble::smoke_group);
    }
    fn render_fog(&self, host: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        if !underground::current(host).roseveil_dungeon() && !labyrinth::fog(host, event) {
            scenery::fog(host, event);
        }
        dungeons::fog(host, event);
    }
    fn entity_size(&self, h: &dyn Host, e: &mut EntitySizeEvent<'_>) {
        if e.entity.kind(h).map(|key| key.id(h).owned_id()).as_deref() == Some("strangely_charming:tumbleweed") {
            *e.size = [0.78, 0.78, 0.39];
        }
    }
    fn entity_tick_post(&self, side: HostSide<'_>, e: &mut EntityTickPostEvent<'_>) {
        let HostSide::Server(h) = side else { return };
        if e.dimension != LEVEL { return; }
        let Some(entity) = h.entity(e.entity) else { return };
        match e.kind {
            "strangely_charming:tumbleweed" => tumbleweeds::tick(h, entity),
            "minecraft:zombie_villager" => roof_jumper::tick(h, entity),
            "minecraft:illusioner" | "minecraft:breeze" => dungeon_bosses::scale_existing(h, entity),
            _ => {}
        }
    }
    fn render_living_pre(&self, h: &dyn ClientHost, e: &mut RenderLivingPreEvent<'_>) -> Flow {
        let rotation = h.camera_entity().and_then(|camera| camera.rotation(h)).unwrap_or([0.; 2]);
        if tumbleweeds::draw(e.entity, rotation, e.draw) { Flow::Cancel } else { Flow::Continue }
    }
    fn entity_outline(&self, _: &dyn ClientHost, event: &mut EntityOutlineEvent<'_>) {
        self.bat_echoes.outline(event);
    }
    fn player_break_speed(&self, side: HostSide, e: &mut PlayerBreakSpeedEvent) -> Flow {
        match side {
            HostSide::Client(h) => {
                let result = inscription::break_speed(h, e.player, e.pos,
                    h.local_player().and_then(|p| p.game_mode(h)) == Some(GameMode::Creative));
                if result == Flow::Cancel { e.new_speed = 0.; }
                result
            }
            HostSide::Server(h) => {
                let creative = h.players().server_players().into_iter().find(|p| p.entity().id() == e.player)
                    .and_then(|p| p.game_mode(h)) == Some(GameMode::Creative);
                let result = inscription::break_speed(h, e.player, e.pos, creative);
                if result == Flow::Cancel {
                    e.new_speed = 0.;
                    if let Some(player) = h.players().server_players().into_iter()
                        .find(|player| player.entity().id() == e.player)
                    {
                        experimentation::warn(h, player);
                    }
                }
                result
            }
        }
    }
    fn left_click_block(&self, h: &mut dyn ServerHost, e: &mut LeftClickBlockEvent) -> Flow {
        can_dig(h, e.pos)
    }
    fn entity_join_level(&self, h: &mut dyn ServerHost, e: &mut EntityJoinLevelEvent<'_>) -> Flow {
        if ancient_columns::is_cap_drop(h, e.subject) {
            return Flow::Cancel;
        }
        outerlands_combat::on_join(h, e);
        Flow::Continue
    }
    fn entity_place(&self, h: &mut dyn ServerHost, e: &mut EntityPlaceEvent) -> Flow {
        ancient_columns::place(h, e)
    }
    fn break_block(&self, h: &mut dyn ServerHost, e: &mut BreakBlockEvent<'_>) -> Flow {
        if let Some(level) = h.players().acting_player().and_then(|player| player.level(h))
            && harp_statue::break_at(h, level, e.pos) == Flow::Cancel
        {
            return Flow::Cancel;
        }
        if graves::MODELS.contains(&e.state.block().id(h).owned_id().as_str())
        {
            return if graves::may_break(h, e.pos) { Flow::Continue } else { Flow::Cancel };
        }
        let result = can_dig(h, e.pos);
        if result == Flow::Continue {
            if let Some(p) = h.players().acting_player() {
                let id = e.state.block().id(h).owned_id();
                if id.starts_with("strangely_charming:runic_capstone_")
                    && h.living(p.entity()).and_then(|living| living.hand_item(h, Hand::Main))
                        .is_some_and(|stack| stack.item().id(h).owned_id() == "strangely_charming:runebreaker")
                {
                    onboarding::capstone_break(h, p, e.pos, e.state.block());
                }
                if p.level(h).and_then(|l| l.block(h, e.pos)).is_some_and(|b| {
                    matches!(
                        b.id(h).owned_id().as_str(),
                        "minecraft:coal_ore" | "minecraft:deepslate_coal_ore"
                    )
                }) {
                    loremaster::event(h, p, "coal", 1);
                }
            }
        }
        result
    }

    fn register_select_item_model_property(
        &self,
        _: &RegistrationContext,
        event: &mut RegisterSelectItemModelPropertyEvent<'_>,
    ) {
        event.register(Identifier::parse(book_covers::PROPERTY).expect("book cover property"), |_: &Tag| {
            Ok((
                |tag: &Tag| match tag {
                    Tag::String(name) => Ok(name.to_string_lossy()),
                    _ => Err("expected an enchantment id".into()),
                },
                |_: &dyn ClientHost, input: &ItemModelPropertyInput<'_>| book_covers::select(input.stack),
            ))
        });
    }

    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        config::register(r);
        fullbright::register(r);
        legacy_tools::register(r);
        kiln_station::register(r);
        table_saw::register(r);
        writing_desk::register(r);
        desk_block_data::register(r);
        item_links::register(r);
        item_id_migration::register(r);
        legendary::register(r);
        ashlar_brazier::register(r);
        moonstone::register(r);
        rune_circle::register(r);
        moonhollow_quartz::register(r);
        redstone_placement::register(r);
        self.village.register(r);
        underground::register(r);
        rubble::register(r);
        atmosphere::register(r);
        self.wind.register(r);
        portal_visuals::particles(r);
        storm::register(r);
        loremaster::register_attachments(r);
        trade_protection::register(r);
        experimentation::register_rune_sounds(r);
        progression::register(r);
        mechanics::register(r);
        gateway::register(r);
        temple_exit::register(r);
        harp_statue::register(r);
        progression::register_ruby(r);
        labyrinth::register(r);
        dungeons::register(r);
        charmonium_music::register(r);
        treasure::register(r);
        outerlands_cache::register(r);
        let terrain = terrain::Terrain::new(r);
        let _ = self.caches.set(terrain.caches());
        let generator = world::Outerlands::new(r, terrain);
        r.register_chunk_generator("briar_terrain", generator);
        let biomes = regions::NAMES.iter().map(|name| BiomeKey::from_parts("strangely_charming", name).expect("valid Outerlands biome")).collect();
        r.register_biome_source("regions", regions::Source(biomes));
        r.register_dimension("outerlands", DimensionSettings {
            min_y: 0,
            height: 256,
            logical_height: 256,
            biome: "strangely_charming:briar_fields".into(),
            generator: "strangely_charming:briar_terrain".into(),
            mod_biome_source: Some("strangely_charming:regions".into()),
            has_fixed_time: true,
            day_cycle: "none".into(),
            ambient_light: 0.,
            sky_light_level: 4.,
            bed_can_set_spawn: "never".into(),
            ..Default::default()
        });
        enchantments::register(r);
        charm_legacy::register(r);
        totems::register(r);
        portable::register(r);
        let _ = self.runebreaker.set(r.item_key("strangely_charming:runebreaker"));
        let _ = self
            .regeneration
            .set(r.effect_key("minecraft:regeneration"));
        let _ = self.strength.set(r.effect_key("minecraft:strength"));
        for (id, part) in [
            ("red_briar", plants::Plant::Briar),
            ("redbark_leaves", plants::Plant::Leaves),
            ("redbark_sapling", plants::Plant::Sapling),
        ] {
            let k = r.block_key(&format!("strangely_charming:{id}"));
            r.block_part(k, part);
        }
        let _ = self.stinky.set(r.effect_key("strangely_charming:stinky"));
        let _ = self
            .leaves
            .set(r.block_key("strangely_charming:redbark_leaves_fruiting"));
        let _ = self
            .seeds
            .set(r.item_key("strangely_charming:red_briar_seeds"));
    }
    fn item_attribute_modifier(&self, event: &mut ItemAttributeModifierEvent<'_>) {
        if self.runebreaker.get() != Some(&event.stack.item()) {
            return;
        }
        let Some(stack) = event.stack.project() else { return };
        let Some(Tag::Compound(enchants)) = stack
            .components()
            .and_then(|components| components.as_nbt().get(&"minecraft:enchantments".into()))
        else {
            return;
        };
        let Some(Tag::Int(level)) = enchants.get(&"minecraft:efficiency".into()) else {
            return;
        };
        if *level <= 0 {
            return;
        }
        // Recovery drops from 50 ticks to an axe's 20 ticks, six ticks per level.
        let recovery_ticks = 50 - 6 * (*level).min(5);
        let bonus = 20.0 / f64::from(recovery_ticks) - 0.4;
        event.modifiers.add(
            Identifier::parse("minecraft:attack_speed").unwrap(),
            AttributeModifier::new(
                Identifier::parse("strangely_charming:runebreaker_recovery").unwrap(),
                bonus,
                AttributeOperation::AddValue,
            ),
            EquipmentSlotGroup::MainHand,
        );
    }
    fn tags_updated(&self, h: &dyn ReloadContext, _: &mut TagsUpdatedEvent) {
        portable::invalidate_tags();
        portable::refresh_tags(h);
    }
    fn modify_default_components(
        &self,
        _: &dyn DataLoadContext,
        e: &mut ModifyDefaultComponentsEvent<'_>,
    ) {
        if e.item == "minecraft:enchanted_book" {
            e.components.insert("minecraft:item_model".into(), "strangely_charming:enchanted_book_covers".into());
            e.components.insert("minecraft:max_stack_size".into(), 16.into());
        }
        if (e.item.starts_with("strangely_charming:runic_capstone_")
            || e.item.starts_with("strangely_charming:runestone_stone_"))
            && let Some(glyph) = progression::glyph(e.item).filter(|&glyph| glyph < 26)
        {
            // Use the enchanting-table font with the same glyph order as the capstones.
            let glyph = char::from(b'A' + glyph).to_string();
            e.components.insert("minecraft:item_name".into(), mod_api::serde_json::json!({
                "text": "Runic Capstone (",
                "extra": [{"text": glyph, "font": "minecraft:alt"}, {"text": ")"}],
            }));
        }
        if matches!(
            e.item,
            "minecraft:potion" | "minecraft:splash_potion" | "minecraft:lingering_potion"
                | "minecraft:mushroom_stew" | "minecraft:rabbit_stew" | "minecraft:beetroot_soup"
        ) {
            e.components
                .insert("minecraft:max_stack_size".into(), 16.into());
        }
    }
    fn right_click_block(&self, side: HostSide, e: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(h) = side else {
            return Flow::Continue;
        };
        let Some(p) = h
            .players()
            .server_players()
            .into_iter()
            .find(|p| p.uuid() == e.click.player)
        else {
            return Flow::Continue;
        };
        let (Some(level), Some(name)) = (p.level(&*h), p.name(&*h).map(str::to_owned)) else {
            return Flow::Continue;
        };
        if dungeons::clicked(h, p, level, e.click.pos)
            || graves::use_grave(h, p, e.click.pos)
            || writing_desk::reject_if_busy(h, p, e.click.pos)
            || table_saw::reject_if_busy(h, p, e.click.pos)
            || totems::use_block(h, p, &e.click)
            || restoration::clicked(h, p, &e.click)
            || inscription::clicked(h, p, &e.click)
            || capstone_label::clicked(h, p, &e.click)
            || (e.click.stack.is_some_and(|s| s.item().id(h).owned_id() == "strangely_charming:rune_chisel") && inscription::open_research(h, p))
            || gateway::activate(h, p, &e.click)
            || gates::clicked(h, p, &e.click)
            || labyrinth::use_block(h, p, level, e.click.pos)
            || enchantments::use_block(h, p, &e.click)
            || e.click.stack.is_some_and(|stack| self.bat_echoes.release(h, p, e.click.hand, stack))
            || quick_harvest::harvest(h, p, level, &e.click).is_some()
        {
            *e.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        let [x, y, z] = e.click.pos;
        let block = level.block(&*h, [x, y, z]);
        let mut acted = false;
        let cmd = |h: &mut dyn ServerHost, line: String| {
            h.commands()
                .run_command(&format!("execute as {name} at @s run {line}"))
        };
        if block.is_some() && block == self.leaves.get().copied() {
            if cmd(
                h,
                format!("setblock {x} {y} {z} strangely_charming:redbark_leaves[persistent=true]"),
            ) {
                cmd(h, format!("give @s strangely_charming:red_fruit"));
                acted = true;
            }
        } else if let Some(stack) = e.click.stack {
            if Some(stack.item()) == self.seeds.get().copied()
                && matches!(
                    block.map(|k| k.id(&*h).owned_id()).as_deref(),
                    Some(
                        "minecraft:dirt"
                            | "minecraft:coarse_dirt"
                            | "minecraft:rooted_dirt"
                            | "minecraft:grass_block"
                    )
                )
            {
                if cmd(
                    h,
                    format!(
                        "execute if block {x} {} {z} minecraft:air run setblock {x} {} {z} strangely_charming:red_briar[age=0]",
                        y + 1,
                        y + 1
                    ),
                ) {
                    cmd(h,"execute unless entity @s[gamemode=creative] run clear @s strangely_charming:red_briar_seeds 1".into());
                    cmd(
                        h,
                        format!(
                            "playsound minecraft:block.sweet_berry_bush.place block @s {x} {} {z} 1 1",
                            y + 1
                        ),
                    );
                    acted = true;
                }
            }
        }
        if acted {
            *e.cancellation_result = InteractionResult::Success;
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
    fn projectile_impact(&self, h: &mut dyn ServerHost, e: &mut ProjectileImpactEvent<'_>) -> Flow {
        self.impacts.observe(&*h, e);
        Flow::Continue
    }
    fn ender_pearl_teleport(
        &self,
        h: &mut dyn ServerHost,
        e: &mut EnderPearlTeleportEvent<'_>,
    ) -> Flow {
        if !labyrinth::travel_allowed(h, e.owner, *e.target, false) {
            return Flow::Cancel;
        }
        self.impacts.landed(h, e)
    }
    fn entity_travel_to_dimension(&self, h: &mut dyn ServerHost, e: &mut EntityTravelToDimensionEvent<'_>) -> Flow {
        if e.dimension != LEVEL { return Flow::Continue; }
        let player = h.players().server_players().into_iter().find(|player| player.entity() == e.entity);
        if player.is_some_and(|player| !gateway::research_allows_entry(h, player)) { Flow::Cancel }
        else { Flow::Continue }
    }
    fn register_commands(&self, _: &mut dyn ServerHost, e: &mut RegisterCommandsEvent<'_>) {
        admin_commands::register(e, false, run_charm_command);
    }
    fn right_click_item(&self, side: HostSide, e: &mut RightClickItemEvent<'_>) -> Flow {
        if let HostSide::Client(h) = &side {
            if e.click.stack.item().id(&**h).owned_id() == "strangely_charming:enlightenment_emerald"
                && !journal::recipes_known()
            {
                quiet_unlock::arm();
            }
        }
        if let HostSide::Server(h) = side {
            if let Some(p) = h.player(e.click.player) {
                let id = e.click.stack.item().id(h).owned_id();
                if id == "strangely_charming:strangely_charming_journal" {
                    inscription::cancel(p.uuid());
                    let active_quest = p.is_secondary_use_active(h) == Some(true)
                        && loremaster::open_active(h, p);
                    if !active_quest {
                        loremaster::reject(p.uuid());
                        journal_store::open(h,p,e.click.hand);
                        progression::open_journal(h, p);
                    }
                    *e.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                if id == "strangely_charming:rune_chisel" && inscription::open_research(h, p) {
                    *e.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                if self.bat_echoes.release(h, p, e.click.hand, e.click.stack)
                    || totems::use_item(h, p, e.click.hand, e.click.stack)
                    || enchantments::use_item(h, p, e.click.hand, e.click.stack)
                {
                    *e.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                if journal_store::use_paper(h,p,e.click.hand,e.click.stack)||frame_builder::use_diagram(h,p,e.click.hand,e.click.stack){*e.cancellation_result=InteractionResult::Success;return Flow::Cancel;}
                if progression::use_gem(h, p, &id, e.click.hand, e.click.stack) || loremaster::use_scroll(h, p, e.click.hand, e.click.stack) {
                    *e.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
            if gates::throw_rune_pearl(h, e.click) {
                *e.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }
    fn living_drops(&self, h: &mut dyn ServerHost, e: &mut LivingDropsEvent<'_>) -> Flow {
        loremaster::capture_death(h, e);
        if dungeon_bosses::drops(h, e) { return Flow::Continue; }
        labyrinth::drops(h, e);
        totems::drops(h, e);
        graves::drops(h, e);
        Flow::Continue
    }
    fn recipe_book_categories(&self, _: HostSide<'_>, e: &mut RecipeBookCategoriesEvent<'_>) {
        kiln_station::categories(e);
    }
    fn player_container_close(&self, h: &mut dyn ServerHost, e: &mut PlayerContainerCloseEvent<'_>) {
        loremaster::tracking::furnace_opened(e.player.uuid(), "", None);
        table_saw::close(h, e);
        writing_desk::close(h, e);
    }
    fn player_respawned(&self, h: &mut dyn ServerHost, event: &mut PlayerRespawnedEvent<'_>) {
        if let Some(player) = h.player(event.player) {
            loremaster::restore_death(h, player);
            graves::respawn(h, player);
        }
    }
    fn item_picked_up(&self, h: &mut dyn ServerHost, event: &mut ItemPickedUpEvent<'_>) {
        loremaster::pickup(h, event);
    }
    fn living_death_post(&self, h: &mut dyn ServerHost, e: &mut LivingDeathPostEvent<'_>) {
        if dungeon_bosses::defeated(h, e) { return; }
        if let Some(player) = e.player { graves::died(h, player); }
        if let Some(victim) = h.entity(e.entity) {
            let kind = victim.kind(h).map(|k| k.id(h).owned_id());
            if kind.as_deref() == Some("minecraft:illusioner") {
                if let Some(attacker) = h
                    .entity(e.attacker)
                    .filter(|a| a.kind(h).map(|k| k.id(h).owned_id()).as_deref() == Some("minecraft:player"))
                {
                    let n = regions::hash(e.entity as i64, e.attacker as i32, e.entity as i32);
                    if n % 100 < 8 {
                        if let (Some(l), Some(pos)) = (victim.level(h), victim.position(h)) {
                            h.commands().run_command(&format!("execute in {} run summon minecraft:item {} {} {} {{Item:{{id:\"strangely_charming:restoration_pearl\",count:1}}}}",l.dimension_id(),pos[0],pos[1],pos[2]));
                        }
                    }
                    let _ = attacker;
                }
            }
            loremaster::tracking::death(h, victim, e.attacker);
        }
        if let (Some(strength), Some(regen)) = (self.strength.get(), self.regeneration.get()) {
            encounters::death(h, e, *strength, *regen);
        }
    }
    fn level_load(&self, h: &mut dyn ServerHost, event: &mut LevelLoadEvent<'_>) {
        legendary::level_load(h, event.dimension);
    }
    fn level_save(&self, _: &mut dyn ServerHost, event: &mut LevelSaveEvent<'_>) {
        if event.dimension == LEVEL {
            dungeons::saved();
        }
    }
    fn potential_spawns(&self, _: &dyn Host, event: &mut PotentialSpawnsEvent<'_>) -> Flow {
        dungeons::spawns(event);
        Flow::Continue
    }
    fn mob_spawn_placement_check(&self, host: &dyn Host, event: &mut MobSpawnPlacementCheckEvent<'_>) {
        dungeons::illusioner(host, event);
    }
    fn server_tick(&self, h: &mut dyn ServerHost, e: &mut ServerTickEvent<'_>) {
        if matches!(e.phase, ServerTickPhase::ServerTickEnd { .. }) {
            self.impacts.clear();
            onboarding::confirm_breaks(h);
            return;
        }
        if !matches!(
            e.phase,
            ServerTickPhase::ServerTickStart {
                world_running: true
            }
        ) {
            return;
        }
        enchantments::tick(h, e.context.tick.get());
        self.bat_echoes.tick(h);
        let tick = e.context.tick.get();
        route_worker::finish(h);
        gateway::tick(h, tick);
        temple_exit::tick(h, tick);
        harp_statue::tick(h);
        labyrinth::tick(h, tick);
        dungeons::tick(h, tick);
        charmonium_music::update(h, tick);
        self.rubble.tick(h);
        storm::tick(h, tick);
        tumbleweeds::spawn(h, tick);
        tumbleweeds::bushes(h, tick);
        encounters::spawn(h, tick);
        self.fires.tick(h);
        progression::enforce_outerlands_entry(h);
        briar_rituals::tick(h, tick);
        dens::tick(h, tick);
        outerlands_cache::tick(h);
        expeditions::tick(h, tick);
        if let Some(caches) = self.caches.get() {
            gates::populate(h, caches);
        }
        totems::tick(h, e.context.tick.get());
        restoration::tick(h);
        portable::tick(h);
        loremaster::tick(h, e.context.tick.get());
        if e.context.tick.get() % 20 == 0 {
            config::sync(h);
            graves::settle(h);
            graves::approach(h);
            gates::cleanup(h);
            ships::populate(h);
            frame_builder::tick(h);
            portal_visuals::server(h);
        }
    }
}



#[cfg(test)]
mod progression_checks;

mod structure_data;

use crate::dev_compat::{OwnedResourceId as _, OwnedEquipment as _};

fn run_charm_command(h: &mut dyn ServerHost, source: &CommandSource, input: &CommandInvocation) -> Result<i32, Box<Text>> {
    let Some(command) = admin_commands::resolve(h, source, input, false) else {
        return Ok(0);
    };
    let mut args = command.literals.iter().map(String::as_str);
    if let CommandSource::Player { player, .. } = source {
        match (args.next(), args.next()) {
            (Some("sc_landing_test"), Some(mode)) => {
                if !gateway::landing_test(h, *player, mode) {
                    return Err(Box::new(Text::literal("The rune is busy. Try the landing test again in a moment.")));
                }
            }
            (Some("scquest"), Some("complete")) => loremaster::complete(h, *player),
            (Some("scrunes"), Some("locate")) => {
                experimentation::locate(h, *player);
            }
            (Some("scrunes"), Some(mode @ ("learnall" | "forgetall"))) => {
                if let Some(mut research) = progression::read(h, *player) {
                    let learn = mode == "learnall";
                    if learn {
                        for glyph in 0..26 { progression::remember(&mut research, glyph); }
                    } else {
                        research.known = 0;
                        research.learned_at.clear();
                    }
                    if progression::save(h, *player, &research) {
                        progression::sync(h, *player, false);
                        progression::msg(h, *player, if learn { "All 26 glyphs learned." } else { "You forgot all 26 glyphs." });
                    }
                }
            }
            (Some("scouterlands"), Some("legendary")) => legendary::command(h, *player, args.next()),
            (Some("scouterlands"), Some("lorecheck")) => {
                let _ = h.commands().run_command("data get entity @e[type=minecraft:villager,sort=nearest,limit=1] VillagerData");
            }
            (Some("scouterlands"), Some(mode)) => stock_outerlands_travel::route(h, *player, mode),
            (Some("find"), _) => stock_outerlands_travel::locate_manor(h, *player),
            (Some("scambience"), _) => {
                progression::msg(h, *player, "This edition has no custom Outerlands ambience.");
            }
            _ => {}
        }
    }
    Ok(1)
}
