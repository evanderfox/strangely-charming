//! Journal/diagram frame construction uses one server-validated placement plan.
use crate::grand_frame;
use crate::progression::{self as p, Place};
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex},
};
#[derive(Clone, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Plan {
    pub at: Place,
    pub base: [i32; 3],
    pub axis: usize,
    pub reverse: bool,
    pub diagram: bool,
    #[serde(default)]
    pub grand: bool,
    #[serde(default)]
    pub diagram_stamp: Option<String>,
}
#[derive(Clone)]
struct Build {
    plan: Plan,
    dimension: String,
    step: usize,
    next: i64,
}
static SELECT: LazyLock<Mutex<BTreeMap<u128, Plan>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
static BUILD: LazyLock<Mutex<BTreeMap<u128, Build>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
static CLIENT: Mutex<Option<Plan>> = Mutex::new(None);
fn send(h: &mut dyn ServerHost, p: PlayerRef, plan: Option<&Plan>) {
    if let Ok(b) = mod_json::to_vec(&mod_json::json!({"frame":plan})) {
        let _ = p.send_payload(
            h,
            &PayloadId("strangely_charming:research".into()),
            PayloadBytes(b),
        );
    }
}
pub fn receive(p: Option<Plan>) {
    let grand = p.as_ref().is_some_and(|plan| plan.grand);
    *CLIENT.lock().unwrap() = p;
    if grand {
        crate::journal::close_for_frame();
    }
}
pub fn select_grand(h: &mut dyn ServerHost, player: PlayerRef) {
    if let Err(message) = grand_frame::can_preview(h, player) {
        p::msg(h, player, &message);
        return;
    }
    let Some(at) = p::place(h, player) else { return };
    let plan = Plan {
        at,
        base: [0; 3],
        axis: 0,
        reverse: false,
        diagram: false,
        grand: true,
        diagram_stamp: None,
    };
    SELECT.lock().unwrap().insert(player.uuid(), plan.clone());
    send(h, player, Some(&plan));
}
pub fn select(h: &mut dyn ServerHost, player: PlayerRef, at: Place, diagram: bool) {
    select_with_stamp(h, player, at, diagram, None);
}
fn select_with_stamp(h: &mut dyn ServerHost, player: PlayerRef, at: Place, diagram: bool, diagram_stamp: Option<String>) {
    let Some(address) = crate::gateway::encode(&at.dimension, at.pos[0], at.pos[2]) else {
        return;
    };
    if !diagram && !p::read(h, player).is_some_and(|d| address.iter().all(|g| p::learned(&d, *g))) {
        return;
    }
    if p::count(h, player, "minecraft:amethyst_block") < 12 {
        p::msg(h, player, "You need 12 amethyst blocks.");
        return;
    }
    let plan = Plan {
        at,
        base: [0; 3],
        axis: 0,
        reverse: false,
        diagram,
        grand: false,
        diagram_stamp,
    };
    SELECT.lock().unwrap().insert(player.uuid(), plan.clone());
    send(h, player, Some(&plan));
}
pub fn diagram(h: &mut dyn ServerHost, player: PlayerRef, at: Place) {
    let Some(address) = crate::gateway::encode(&at.dimension, at.pos[0], at.pos[2]) else {
        return;
    };
    if !p::read(h, player).is_some_and(|d| address.iter().all(|g| p::learned(&d, *g))) {
        return;
    }
    let (Some(key), Some(_)) = (
        h.item_key(&Identifier::parse("strangely_charming:portal_diagram").unwrap()),
        h.player(player.uuid()),
    ) else {
        return;
    };
    let mut s = ItemStack::of(key);
    let Ok(json) = mod_json::to_string(&at) else {
        return;
    };
    let stamp = crate::loremaster::tracking::nonce();
    let tag: Compound = [
        ("sc_portal_diagram".into(), Tag::String(json.as_str().into())),
        ("sc_diagram_stamp".into(), Tag::String(stamp.as_str().into())),
    ].into();
    if s.apply_components(&[("minecraft:custom_data".into(), Tag::Compound(tag))].into())
        .is_err()
    {
        return;
    }
    let ok = h.transaction(|h, _| {
        (p::count(h, player, "minecraft:paper") > 0
        && p::count(h, player, "strangely_charming:rune_dust") > 0
        && p::consume(h, player, "minecraft:paper", 1)
        && p::consume(h, player, "strangely_charming:rune_dust", 1)
        && player.give_stack(h, s).is_ok()).then_some(()).ok_or(())
    }).is_ok();
    if ok { crate::loremaster::tracking::diagram(h, player, &stamp, false); }
}
pub fn use_diagram(h: &mut dyn ServerHost, p: PlayerRef, _hand: Hand, s: &ItemStack) -> bool {
    if s.item().id(h).owned_id() != "strangely_charming:portal_diagram" {
        return false;
    }
    let data = s
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()));
    if let Some(Tag::Compound(v)) = data {
        if let Some(Tag::String(v)) = v.get(&"sc_portal_diagram".into()) {
            if let Ok(at) = mod_json::from_str::<Place>(&v.to_string_lossy()) {
                select_with_stamp(h, p, at, true, crate::loremaster::custom_string(s, "sc_diagram_stamp"));
            }
        }
    }
    true
}
fn ring(p: &Plan) -> Vec<[i32; 3]> {
    let mut out = vec![];
    for (a, y) in [
        (1, 0),
        (2, 0),
        (3, 0),
        (4, 1),
        (4, 2),
        (4, 3),
        (3, 4),
        (2, 4),
        (1, 4),
        (0, 3),
        (0, 2),
        (0, 1),
    ] {
        let mut at = p.base;
        at[p.axis] += if p.reverse { 4 - a } else { a };
        at[1] += y;
        out.push(at);
    }
    out
}
pub(crate) fn free(h: &dyn Host, l: LevelRef, pos: [i32; 3]) -> bool {
    l.is_loaded(h, pos)
        && l.block_state(h, pos)
            .and_then(|s| h.block_states().replaceable(s))
            .unwrap_or(false)
}
pub fn commit(h: &mut dyn ServerHost, p: PlayerRef, base: [i32; 3], axis: usize, reverse: bool) {
    let Some(mut plan) = SELECT.lock().unwrap().get(&p.uuid()).cloned() else {
        return;
    };
    let Some(pos) = p.entity().position(h) else {
        return;
    };
    let Some(l) = p.level(h) else { return };
    if ![0, 2].contains(&axis)
        || base.iter().any(|v| !(-30_000_000..=30_000_000).contains(v))
        || p.may_build(h) != Some(true)
        || (0..3)
            .map(|i| (pos[i] - base[i] as f64).powi(2))
            .sum::<f64>()
            > 100.
    {
        return;
    }
    plan.base = base;
    plan.axis = axis;
    plan.reverse = reverse;
    if plan.grand {
        if l.dimension_id() != plan.at.dimension {
            cancel(p.uuid());
            send(h, p, None);
            return;
        }
        let gate = grand_frame::geometry(l.dimension_id(), base, axis, reverse);
        match grand_frame::place(h, p, l, &gate) {
            Ok(()) => {
                cancel(p.uuid());
                send(h, p, None);
                p::msg(h, p, "The Outerlands frame is ready to carve.");
            }
            Err(message) => p::msg(h, p, &message),
        }
        return;
    }
    let blocks = ring(&plan);
    if !blocks.iter().all(|p| free(h, l, *p)) || p::count(h, p, "minecraft:amethyst_block") < 12 {
        p::msg(
            h,
            p,
            "There is not enough space or amethyst for this frame.",
        );
        return;
    }
    if plan.diagram {
        let Some((slot, s)) =
            p.inventory_slots(h)
                .unwrap_or_default()
                .into_iter()
                .find(|(_, s)| {
                    s.item().id(h).owned_id() == "strangely_charming:portal_diagram"
                        && crate::loremaster::custom_string(s, "sc_diagram_stamp") == plan.diagram_stamp
                        && s.components()
                            .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
                            .is_some_and(|v| {
                                if let Tag::Compound(c) = v {
                                    c.get(&"sc_portal_diagram".into()).is_some_and(|v| {
                                        if let Tag::String(s) = v {
                                            mod_json::from_str::<Place>(&s.to_string_lossy())
                                                .is_ok_and(|at| {
                                                    at.dimension == plan.at.dimension
                                                        && at.pos == plan.at.pos
                                                })
                                        } else {
                                            false
                                        }
                                    })
                                } else {
                                    false
                                }
                            })
                })
        else {
            return;
        };
        if p.set_inventory_slot(h, slot, s.shrink(1)).is_err() {
            return;
        }
    }
    SELECT.lock().unwrap().remove(&p.uuid());
    send(h, p, None);
    let now = l.game_time(h).unwrap_or(0);
    BUILD.lock().unwrap().insert(
        p.uuid(),
        Build {
            plan,
            dimension: l.dimension_id().into(),
            step: 0,
            next: now,
        },
    );
}
pub fn tick(h: &mut dyn ServerHost) {
    let ids: Vec<_> = BUILD.lock().unwrap().keys().copied().collect();
    for id in ids {
        let Some(p) = h.player(id) else {
            BUILD.lock().unwrap().remove(&id);
            continue;
        };
        let Some(mut build) = BUILD.lock().unwrap().get(&id).cloned() else {
            continue;
        };
        let Some(l) = p.level(h) else { continue };
        if l.dimension_id() != build.dimension {
            BUILD.lock().unwrap().remove(&id);
            continue;
        }
        let now = l.game_time(h).unwrap_or(0);
        if now < build.next {
            continue;
        }
        let blocks = ring(&build.plan);
        let pos = blocks[build.step];
        if !free(h, l, pos) || !p::consume(h, p, "minecraft:amethyst_block", 1) {
            p::msg(
                h,
                p,
                "Frame construction stopped; remaining materials were kept.",
            );
            BUILD.lock().unwrap().remove(&id);
            continue;
        }
        let Some(state) = h.block_state_id("minecraft:amethyst_block") else {
            continue;
        };
        let _ = l.set_block(
            h,
            pos,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
        p.entity()
            .play_sound(h, "minecraft:block.amethyst_block.place", 0.8, 1.);
        build.step += 1;
        build.next = now + 20;
        if build.step == 12 {
            if !blocks.iter().all(|pos| {
                l.block(h, *pos)
                    .is_some_and(|b| b.id(h).owned_id() == "minecraft:amethyst_block")
            }) {
                p::msg(h, p, "The incomplete frame could not be inscribed.");
                BUILD.lock().unwrap().remove(&id);
                continue;
            }

            let address = crate::gateway::encode(
                &build.plan.at.dimension,
                build.plan.at.pos[0],
                build.plan.at.pos[2],
            )
            .unwrap();
            let face = if build.plan.axis == 0 {
                if build.plan.reverse { "north" } else { "south" }
            } else if build.plan.reverse {
                "east"
            } else {
                "west"
            };
            for (pos, g) in blocks.iter().zip(address) {
                if l.block(h, *pos)
                    .is_some_and(|b| b.id(h).owned_id() == "minecraft:amethyst_block")
                {
                    if let Some(s) = h.block_state_id(&format!(
                        "strangely_charming:inscribed_amethyst_{g}[facing={face}]"
                    )) {
                        let _ = l.set_block(
                            h,
                            *pos,
                            s,
                            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                        );
                    }
                }
            }
            let [a, b, c] = build.plan.base;
            h.commands().run_command(&format!(
                "execute in {} run summon minecraft:lightning_bolt {a} {b} {c} {{visual_only:1b}}",
                l.dimension_id()
            ));
            p::msg(
                h,
                p,
                "Your portal frame is ready. Use Flint and Steel on its carved face.",
            );
            if let Some(stamp) = build.plan.diagram_stamp.as_ref()
                && blocks.iter().all(|pos| l.block(h, *pos).is_some_and(|b| b.id(h).owned_id().starts_with("strangely_charming:inscribed_amethyst_")))
            {
                crate::loremaster::tracking::diagram(h, p, stamp, true);
            }
            BUILD.lock().unwrap().remove(&id);
        } else {
            BUILD.lock().unwrap().insert(id, build);
        }
    }
}
fn preview(h: &dyn ClientHost, p: &Plan) -> Option<Plan> {
    let Some(CrosshairTarget::Block { pos, hit, .. }) = h.crosshair_target() else {
        return None;
    };
    let eye = h.camera()?.position;
    let mut q = p.clone();
    q.base = [
        pos.x + hit.face[0],
        pos.y + hit.face[1],
        pos.z + hit.face[2],
    ];
    q.axis = if (eye[0] - q.base[0] as f64).abs() > (eye[2] - q.base[2] as f64).abs() {
        2
    } else {
        0
    };
    q.reverse = if q.axis == 0 {
        eye[2] < q.base[2] as f64
    } else {
        eye[0] > q.base[0] as f64
    };
    q.base[q.axis] -= if q.grand { grand_frame::SIZE / 2 } else { 2 };
    Some(q)
}
pub fn client_tick(h: &mut dyn ClientHost) {
    if h.clock().is_none() {
        *CLIENT.lock().unwrap() = None;
        *ERRORS.lock().unwrap() = None;
    }
}
pub fn input(h: &dyn ClientHost, e: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
    let Some(p) = CLIENT.lock().unwrap().clone() else {
        return Flow::Continue;
    };
    e.swing_hand = false;
    if e.key == InteractionKey::Use {
        if let Some(plan) = preview(h, &p) {
            crate::journal::queue(p::Request::CommitBuild {
                base: plan.base,
                axis: plan.axis,
                reverse: plan.reverse,
            });
        }
    }
    Flow::Cancel
}
#[derive(Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct FrameErrors {
    dimension: String,
    positions: Vec<[i32; 3]>,
}

static ERRORS: Mutex<Option<(FrameErrors, std::time::Instant)>> = Mutex::new(None);

pub fn show_errors(h: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, positions: &[[i32; 3]]) {
    let errors = FrameErrors { dimension: level.dimension_id().into(), positions: positions.to_vec() };
    if let Ok(bytes) = mod_json::to_vec(&mod_json::json!({"frame_errors": errors})) {
        let _ = player.send_payload(h, &PayloadId("strangely_charming:research".into()), PayloadBytes(bytes));
    }
}

pub fn receive_errors(errors: FrameErrors) {
    *ERRORS.lock().unwrap() = Some((errors, std::time::Instant::now()));
}

pub fn draw(h: &dyn ClientHost, e: &mut SubmitCustomGeometryEvent<'_>) {
    if h.mod_screen().is_some() {
        return;
    }
    let mut preview_blocks = vec![];
    if let Some(p) = CLIENT.lock().unwrap().as_ref().and_then(|p| preview(h, p))
        && let Some(level) = h.level(h.dimension())
    {
        let positions = if p.grand {
            let gate = grand_frame::geometry(h.dimension(), p.base, p.axis, p.reverse);
            preview_blocks.extend(grand_frame::opening(&gate)
                .filter(|&pos| !free(h, level, pos)).map(|pos| (pos, 0x99ef4040)));
            gate.ring().into_iter().chain(grand_frame::corners(&gate)).collect()
        } else {
            ring(&p)
        };
        preview_blocks.extend(positions.into_iter().map(|pos| {
            (pos, if free(h, level, pos) { 0x9945ed70 } else { 0x99ef4040 })
        }));
    } else if let Some((errors, at)) = ERRORS.lock().unwrap().as_ref()
        && errors.dimension == h.dimension() && at.elapsed().as_secs() < 4
    {
        preview_blocks.extend(errors.positions.iter().map(|&pos| (pos, 0xcee94343)));
    }
    if preview_blocks.is_empty() { return; }
    draw_boxes(e, preview_blocks);
}

fn draw_boxes(e: &mut SubmitCustomGeometryEvent<'_>, blocks: Vec<([i32; 3], u32)>) {
    let mut lines = vec![];
    let mut quads = vec![];
    for (at, color) in blocks {
        let inset = if color == 0x9945ed70 { 0. } else { -0.005 };
        let edge = 1. - 2. * inset;
        let [x, y, z] = at.map(|v| f64::from(v) + inset);
        for face in [
            [
                [x, y, z],
                [x + edge, y, z],
                [x + edge, y + edge, z],
                [x, y + edge, z],
            ],
            [
                [x, y, z + edge],
                [x, y + edge, z + edge],
                [x + edge, y + edge, z + edge],
                [x + edge, y, z + edge],
            ],
            [
                [x, y, z],
                [x, y + edge, z],
                [x, y + edge, z + edge],
                [x, y, z + edge],
            ],
            [
                [x + edge, y, z],
                [x + edge, y, z + edge],
                [x + edge, y + edge, z + edge],
                [x + edge, y + edge, z],
            ],
            [
                [x, y, z],
                [x, y, z + edge],
                [x + edge, y, z + edge],
                [x + edge, y, z],
            ],
            [
                [x, y + edge, z],
                [x + edge, y + edge, z],
                [x + edge, y + edge, z + edge],
                [x, y + edge, z + edge],
            ],
        ] {
            quads.push(WorldQuad::new(
                face,
                0x28000000 | (color & 0xffffff),
                WorldDepth::Tested,
            ));
        }
        for dy in [0., edge] {
            for (a, b) in [
                ([x, y + dy, z], [x + edge, y + dy, z]),
                ([x + edge, y + dy, z], [x + edge, y + dy, z + edge]),
                ([x + edge, y + dy, z + edge], [x, y + dy, z + edge]),
                ([x, y + dy, z + edge], [x, y + dy, z]),
            ] {
                lines.push(WorldLine::new(a, b, color, 2., WorldDepth::Tested));
            }
        }
        for (dx, dz) in [(0., 0.), (edge, 0.), (0., edge), (edge, edge)] {
            lines.push(WorldLine::new(
                [x + dx, y, z + dz],
                [x + dx, y + edge, z + dz],
                color,
                2.,
                WorldDepth::Tested,
            ));
        }
    }
    let _ = e.draw.quads(&quads);
    let _ = e.draw.lines(&lines);
}
pub fn hud(h: &dyn ClientHost, e: &mut RenderGuiPostEvent<'_>) {
    let preview = CLIENT.lock().unwrap();
    let Some(plan) = preview.as_ref() else { return };
    if h.hud_mode() == HudMode::AllVisible && h.mod_screen().is_none() {
        let y = e.draw.size()[1] * 0.72;
        let message = if plan.grand {
            "Right-click to place the uncarved frame. Press Esc to cancel."
        } else {
            "Right-click to place portal. Press Esc to cancel."
        };
        crate::status_text::centered(e.draw, message, y, 1., 1.);
    }
}
pub fn cancel(p: u128) {
    SELECT.lock().unwrap().remove(&p);
}

pub fn cancel_preview()->bool{let canceled=CLIENT.lock().unwrap().take().is_some();if canceled{crate::journal::queue(p::Request::CancelBuild);}canceled}

use crate::dev_compat::{OwnedResourceId as _, OwnedInventory as _};
