//! The kernel lock: why a document can cross threads at all.
//!
//! xdm's values are `Rc`: a document's names are `Rc<str>`, a tree a
//! builder makes shares them with the tree it copied from, and a document
//! fills its namespace table the first time the namespace axis asks
//! (tree.rs, NsTable). Two threads touching one document — or two
//! documents that share a name — would race on a reference count. A
//! compiled [`xpath_ir::plan::Plan`] holds no `Rc` and is `Send + Sync`
//! by itself (plan.rs asserts it); a document is not.
//!
//! So every touch of xdm's data — parsing a document, evaluating over it,
//! reading a node, dropping either — happens while this one process-wide
//! lock is held, and [`Locked`] is the only way a handle holds such data:
//! it hands its contents out only against a [`Guard`]. The lock is
//! re-entrant on its own thread (a host function called from inside an
//! evaluation may read the nodes it was given), and evaluations are
//! therefore serialized; compiling is not, and needs no lock.
//!
//! What this does NOT allow: a host function that waits on another thread
//! which itself touches a document, a node or an evaluation — that thread
//! waits for this lock, held by the waiting one.

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};

static LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    static HELD: Cell<bool> = const { Cell::new(false) };
}

/// The lock, held: the proof [`Locked::get`] asks for.
pub struct Guard(Option<MutexGuard<'static, ()>>);

/// Take the lock, or ride on this thread's hold of it.
pub fn lock() -> Guard {
    if HELD.with(Cell::get) {
        return Guard(None);
    }
    // a panic inside an evaluation poisons nothing this lock protects: the
    // data is the handles', each whole between touches
    let g = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    HELD.with(|h| h.set(true));
    Guard(Some(g))
}

/// Whether this thread holds the lock (it is inside an evaluation).
pub fn held() -> bool {
    HELD.with(Cell::get)
}

impl Drop for Guard {
    fn drop(&mut self) {
        if self.0.is_some() {
            HELD.with(|h| h.set(false));
        }
    }
}

/// Data only touched under the lock.
pub struct Locked<T>(T);

// SAFETY: a Locked's contents are reached only through `get` and
// `get_mut`, each of which takes a Guard, so every touch of them —
// including the reference counts of the `Rc`s inside — happens on the one
// thread that holds the process-wide lock at that moment. Dropping one is
// the owner's job, under the lock too (each owner's Drop takes it).
unsafe impl<T> Send for Locked<T> {}
unsafe impl<T> Sync for Locked<T> {}

impl<T> Locked<T> {
    pub fn new(value: T, _g: &Guard) -> Locked<T> {
        Locked(value)
    }

    pub fn get<'a>(&'a self, _g: &'a Guard) -> &'a T {
        &self.0
    }

    pub fn get_mut<'a>(&'a mut self, _g: &'a Guard) -> &'a mut T {
        &mut self.0
    }
}
