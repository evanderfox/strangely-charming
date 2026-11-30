use crate::{
    loremaster::tracking::TripOrigin,
    progression::{self, Place},
    rune_routes,
};
use mod_api::*;
use std::{collections::VecDeque, sync::Mutex, thread::JoinHandle, time::Instant};

pub struct Jump {
    pub player: u128,
    pub at: [i32; 3],
    pub glyph: u8,
    pub outcome: u8,
    pub route: Option<TripOrigin>,
    pub to: Place,
}

struct Search {
    jump: Jump,
    border: Option<[f64; 4]>,
    other: Vec<String>,
}

struct Waiting {
    player: u128,
    task: JoinHandle<Jump>,
}

static QUEUE: Mutex<(VecDeque<Search>, Option<Waiting>)> = Mutex::new((VecDeque::new(), None));

pub fn reset() {
    *QUEUE.lock().unwrap() = (VecDeque::new(), None);
}

pub fn push(h: &dyn ServerHost, level: LevelRef, jump: Jump) -> bool {
    let mut queue = QUEUE.lock().unwrap();
    if queue
        .0
        .iter()
        .any(|search| search.jump.player == jump.player)
        || queue
            .1
            .as_ref()
            .is_some_and(|waiting| waiting.player == jump.player)
    {
        return true;
    }
    if queue.0.len() >= 8 {
        return false;
    }
    let border = level.world_border(h);
    let other = rune_routes::other_structures(h);
    queue.0.push_back(Search {
        jump,
        border,
        other,
    });
    true
}

pub fn launch<L>(locator: impl FnOnce(&str) -> Option<L>)
where
    L: Fn(&str, [i32; 3], i32) -> Option<[i32; 3]> + Send + 'static,
{
    let mut queue = QUEUE.lock().unwrap();
    if queue.1.is_some() {
        return;
    }
    let Some(Search {
        mut jump,
        border,
        other,
    }) = queue.0.pop_front()
    else {
        return;
    };
    let locator = locator(&jump.to.dimension);
    let player = jump.player;
    let task = std::thread::spawn(move || {
        let start = Instant::now();
        if let Some(locator) = locator {
            jump.to = rune_routes::resolve(jump.at, jump.to, border, &other, locator);
        } else {
            jump.to.rune_arrival = Some(rune_routes::Arrival::Empty);
        }
        if start.elapsed().as_millis() > 25 {
            eprintln!(
                "SC detached rune structure lookup took {} ms",
                start.elapsed().as_millis()
            );
        }
        jump
    });
    queue.1 = Some(Waiting { player, task });
}

pub fn finish(h: &mut dyn ServerHost) {
    let ready = {
        let mut queue = QUEUE.lock().unwrap();
        if !queue
            .1
            .as_ref()
            .is_some_and(|waiting| waiting.task.is_finished())
        {
            return;
        }
        queue.1.take()
    };
    let Some(Ok(jump)) = ready.map(|waiting| waiting.task.join()) else {
        return;
    };
    let Some(player) = h.player(jump.player) else {
        return;
    };
    if player.level(h).map(|level| level.dimension_id()) != Some(jump.to.dimension.as_str()) {
        return;
    }
    let Some(pos) = player.entity().block_position(h) else {
        return;
    };
    if pos
        .into_iter()
        .zip(jump.at)
        .any(|(a, b)| a.abs_diff(b) > 24)
    {
        return;
    }
    let dimension = jump.to.dimension.clone();
    let Some(to) = crate::destinations::bind(h, &dimension, jump.at, jump.glyph, || Some(jump.to))
    else {
        progression::msg(
            h,
            player,
            "Could not save this rune's destination. Try again.",
        );
        return;
    };
    crate::experimentation::start_jump(h, player, to, jump.glyph, jump.outcome, jump.route);
}
