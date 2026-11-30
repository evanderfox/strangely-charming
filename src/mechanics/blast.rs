use std::cell::{Cell, RefCell};
use std::collections::HashSet;

thread_local! {
    static PRIMES: RefCell<HashSet<([i32; 3], u64)>> = RefCell::new(HashSet::new());
    static BLAST: Cell<Option<u32>> = const { Cell::new(None) };
}

pub fn queue_safe_prime(pos: [i32; 3], angle: f64) {
    PRIMES.with_borrow_mut(|primed| primed.insert((pos, angle.to_bits())));
}

pub fn take_safe_prime(pos: [i32; 3], angle: f64) -> bool {
    PRIMES.with_borrow_mut(|primed| primed.remove(&(pos, angle.to_bits())))
}

/// Scoped source identity, including explosions triggered inside other callbacks.
pub struct SafeBlast(Option<u32>);

impl SafeBlast {
    pub fn enter(id: u32) -> Option<Self> {
        (!Self::contains(id)).then(|| Self(BLAST.replace(Some(id))))
    }

    pub fn contains(id: u32) -> bool {
        BLAST.get() == Some(id)
    }
}

impl Drop for SafeBlast {
    fn drop(&mut self) {
        BLAST.set(self.0);
    }
}
