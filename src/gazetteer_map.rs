//! Ask the pinned native bridge for a map ID as part of the journal's inventory transaction.
use mod_api::*;
use std::cell::Cell;

pub const ALLOCATE_ID: i32 = i32::MIN;

enum Allocation {
    Idle,
    Requested([i32; 3]),
    Allocated(i32),
}

thread_local! {
    static ALLOCATION: Cell<Allocation> = const { Cell::new(Allocation::Idle) };
}

pub fn allocate(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) -> Option<i32> {
    ALLOCATION.replace(Allocation::Requested(at));
    let accepted = level.set_map_data(host, ALLOCATE_ID, &[]);
    match (accepted, ALLOCATION.replace(Allocation::Idle)) {
        (true, Allocation::Allocated(map)) => Some(map),
        _ => None,
    }
}

pub fn take_request() -> Option<[i32; 3]> {
    match ALLOCATION.replace(Allocation::Idle) {
        Allocation::Requested(at) => Some(at),
        _ => None,
    }
}

pub fn allocated(id: i32) {
    ALLOCATION.set(Allocation::Allocated(id));
}
