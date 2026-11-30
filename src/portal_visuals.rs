//! One animated destination picture per gateway, rendered through public pipelines.
use mod_api::*;
use mod_serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{LazyLock, Mutex, OnceLock},
};
pub const THEMES: [&str; 10] = [
    "generic",
    "unknown",
    "nether",
    "end",
    "jungle",
    "briar_fields",
    "moonhollow",
    "thunderwaste",
    "blighted_city",
    "roseveil",
];
#[derive(Clone, Serialize, Deserialize)]
#[serde(crate = "mod_serde")]
pub struct Window {
    base: [i32; 3],
    axis: usize,
    size: i32,
    #[serde(default)]
    sculpted: bool,
    theme: String,
    stamp: u64,
}
#[derive(Default)]
struct Client {
    windows: Vec<Window>,
    pipelines: BTreeMap<String, RenderPipelineRef>,
}
static CLIENT: LazyLock<Mutex<Client>> = LazyLock::new(|| Mutex::new(Client::default()));
static PARTICLES: OnceLock<[ParticleKey; 4]> = OnceLock::new();
pub fn particles(r: &mut dyn Registrar) {
    let _ = PARTICLES.set([
        r.particle_key("minecraft:flame"),
        r.particle_key("minecraft:reverse_portal"),
        r.particle_key("minecraft:glow"),
        r.particle_key("minecraft:dust"),
    ]);
}
static SENT: LazyLock<Mutex<BTreeMap<u128, Vec<u8>>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
fn id(s: &str) -> Identifier {
    Identifier::parse(s).unwrap()
}
pub fn register(e: &mut RegisterRenderPipelinesEvent<'_>) {
    for theme in THEMES {
        e.register(
            RenderPipeline::new(
                id(&format!("strangely_charming:portal_{theme}")),
                id("strangely_charming:core/portal"),
                PipelineBlend::Translucent,
                WorldDepth::Tested,
            )
            .vertex_shader(id("minecraft:core/position_tex_color"))
            .textured(PipelineTexture::Sprite(id(&format!(
                "strangely_charming:block/portal_picture_{theme}"
            )))),
        );
    }
}
pub fn setup(h: &dyn ClientReloadHost) {
    let mut c = CLIENT.lock().unwrap();
    c.pipelines.clear();
    for theme in THEMES {
        if let Ok(handle) = h
            .render_assets()
            .render_pipeline(&id(&format!("strangely_charming:portal_{theme}")))
        {
            c.pipelines.insert(theme.into(), handle);
        }
    }
}
pub fn reset() {
    SENT.lock().unwrap().clear();
    CLIENT.lock().unwrap().windows.clear();
}
pub fn disconnected(id: u128) {
    SENT.lock().unwrap().remove(&id);
}
pub fn receive(w: Vec<Window>) {
    if w.len() <= 24 {
        CLIENT.lock().unwrap().windows = w;
        crate::rune_hud::invalidate();
    }
}
fn theme(h: &dyn ServerHost, p: PlayerRef, g: &crate::gateway::Gate) -> String {
    let Some(d) = crate::progression::read(h, p) else {
        return "unknown".into();
    };
    if g.unknown
        || (!g.grand
            && g.glyphs
                .iter()
                .flatten()
                .any(|g| !crate::progression::learned(&d, *g)))
    {
        return "unknown".into();
    }
    if g.grand { return "briar_fields".into(); }
    match g.target.dimension.as_str() {
        "minecraft:the_nether" => "nether".into(),
        "minecraft:the_end" => "end".into(),
        crate::LEVEL => {
            let seed = h
                .level(crate::LEVEL)
                .and_then(|l| l.seed(h))
                .or_else(|| p.level(h).and_then(|l| l.seed(h)))
                .unwrap_or(0);
            crate::regions::NAMES[crate::regions::at(seed, g.target.pos[0], g.target.pos[2])].into()
        }
        _ => {
            let biome = h
                .level(&g.target.dimension)
                .and_then(|l| l.biome_at(h, g.target.pos))
                .unwrap_or_default();
            if biome.contains("jungle") {
                "jungle".into()
            } else {
                "generic".into()
            }
        }
    }
}
pub fn server(h: &mut dyn ServerHost) {
    for p in h.players().server_players() {
        let windows: Vec<_> = crate::gateway::nearby(h, p)
            .into_iter()
            .map(|g| Window {
                base: g.base,
                axis: g.axis,
                size: g.size,
                sculpted: g.sculpted,
                theme: theme(h, p, &g),
                stamp: g.glyphs.iter().fold(1u64, |v, g| {
                    v.wrapping_mul(31)
                        .wrapping_add(g.map_or(27, |g| g as u64 + 1))
                }),
            })
            .collect();
        if let Ok(b) = mod_json::to_vec(&mod_json::json!({"portals":windows})) {
            let mut sent = SENT.lock().unwrap();
            if sent.get(&p.uuid()) != Some(&b) {
                if p.send_payload(
                    h,
                    &PayloadId("strangely_charming:research".into()),
                    PayloadBytes(b.clone()),
                )
                .is_ok()
                {
                    sent.insert(p.uuid(), b);
                }
            }
        }
    }
}
pub fn tick(h: &mut dyn ClientHost) {
    if !crate::config::visual().destination_portals {
        return;
    }
    if h.clock().is_none() {
        CLIENT.lock().unwrap().windows.clear();
        return;
    }
    let Some(clock) = h.clock() else { return };
    if h.is_paused() || clock.game_time % 4 != 0 {
        return;
    }
    let windows = CLIENT.lock().unwrap().windows.clone();
    for w in windows {
        let Some(keys) = PARTICLES.get() else {
            continue;
        };
        let k = keys[if w.theme == "nether" {
            0
        } else if w.theme == "end" || w.theme == "unknown" {
            1
        } else {
            2
        }];
        let seed = crate::regions::hash(clock.game_time, w.base[0], w.base[2]);
        let n = (w.size - 2) as f64;
        let mut q = w.base.map(|v| v as f64 + 0.5);
        if w.sculpted {
            let (x, y) = crate::grand_frame::slots(b'P').nth((seed % 13) as usize).unwrap();
            q[w.axis] += f64::from(x);
            q[1] += f64::from(y);
        } else {
            q[w.axis] += 1. + (seed % 1000) as f64 / 1000. * n;
            q[1] += 1. + ((seed >> 12) % 1000) as f64 / 1000. * n;
        }
        let mut vel = [0., 0.01, 0.];
        vel[2 - w.axis] = if seed & 1 == 0 { 0.035 } else { -0.035 };
        let tinted = w.theme != "nether" && w.theme != "end" && w.theme != "unknown";
        let mut options = ParticleOptions::simple(if tinted { keys[3] } else { k });
        if tinted {
            options.scale = 0.55;
            options.color = match w.theme.as_str() {
                "briar_fields" => [0.9, 0.2, 0.25, 1.],
                "moonhollow" => [0.55, 0.6, 1., 1.],
                "thunderwaste" => [0.9, 0.72, 0.32, 1.],
                "blighted_city" => [0.35, 0.65, 0.25, 1.],
                "roseveil" => [1., 0.55, 0.8, 1.],
                "jungle" => [0.2, 0.9, 0.35, 1.],
                _ => [0.45, 0.8, 0.75, 1.],
            };
        }
        h.add_particle(&options, q, vel);
    }
}
pub fn draw(h: &dyn ClientHost, e: &mut SubmitCustomGeometryEvent<'_>) {
    let c = CLIENT.lock().unwrap();
    for w in &c.windows {
        if ![5, 9].contains(&w.size) || ![0, 2].contains(&w.axis) { continue; }
        let square = |left: f32, right: f32, bottom: f32, top: f32| {
            [(left,top),(left,bottom),(right,bottom),(right,top)].map(|(x,y)| {
                let mut point = w.base.map(f64::from);
                point[w.axis] += f64::from(x);
                point[1] += f64::from(y);
                point[2 - w.axis] += 0.5;
                point
            })
        };
        let quads: Vec<_> = if w.sculpted {
            crate::grand_frame::slots(b'P').map(|(x,y)| {
                let x = x as f32;
                let y = y as f32;
                let u = (x - 2.) / 5.;
                let v = (5. - y) / 5.;
                PipelineQuad::new(square(x,x+1.,y,y+1.), [[u,v],[u,v+0.2],[u+0.2,v+0.2],[u+0.2,v]], 0xffffffff)
            }).collect()
        } else {
            vec![PipelineQuad::spanning(square(1.,(w.size-1) as f32,1.,(w.size-1) as f32), 0xffffffff)]
        };
        if crate::config::visual().destination_portals
            && let Some(handle) = c.pipelines.get(&w.theme)
            && e.draw.pipeline_quads(*handle, &quads).is_ok()
        {
            continue;
        }
        let fallback: Vec<_> = quads.iter().map(|quad|
            WorldQuad::new(quad.corners, 0xdc7f4fce, WorldDepth::Tested)).collect();
        let _ = e.draw.quads(&fallback);
    }
    let _ = h;
}

/// Portal cells have no vanilla selection shape; aim at the whole plane instead.
pub fn aim(h: &dyn ClientHost) -> Option<[i32; 3]> {
    let camera = h.camera_entity()?;
    let eye = camera.eye_position(h)?;
    let dir = camera.view_vector(h)?;
    let c = CLIENT.lock().unwrap();
    let blocked = h.crosshair_target().and_then(|t| {
        if let CrosshairTarget::Block { hit, .. } = t {
            Some(
                (hit.point[0] - eye[0])
                    .hypot(hit.point[2] - eye[2])
                    .hypot(hit.point[1] - eye[1]),
            )
        } else {
            None
        }
    });
    c.windows
        .iter()
        .filter_map(|w| {
            if ![0, 2].contains(&w.axis) {
                return None;
            }
            let normal = 2 - w.axis;
            if dir[normal].abs() < 0.0001 {
                return None;
            }
            let t = (w.base[normal] as f64 + 0.5 - eye[normal]) / dir[normal];
            if t < 0. || t > 6. || blocked.is_some_and(|d| d < t - 0.05) {
                return None;
            }
            let point = std::array::from_fn::<_, 3, _>(|i| eye[i] + dir[i] * t);
            if w.sculpted {
                let x = point[w.axis].floor() as i32 - w.base[w.axis];
                let y = point[1].floor() as i32 - w.base[1];
                if !crate::grand_frame::slots(b'P').any(|cell| cell == (x,y)) {
                    return None;
                }
            }
            if point[w.axis] <= w.base[w.axis] as f64 + 1.
                || point[w.axis] >= w.base[w.axis] as f64 + (w.size - 1) as f64
                || point[1] <= w.base[1] as f64 + 1.
                || point[1] >= w.base[1] as f64 + (w.size - 1) as f64
            {
                return None;
            }
            Some((point.map(|v| v.floor() as i32), t))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
}
