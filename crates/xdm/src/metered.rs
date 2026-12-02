//! The heap an evaluation holds (cl plan-0445, decision 717(c)): a global
//! allocator over the system's that counts the bytes live on each thread,
//! so a memory ceiling (xpath-ir's `ctx::Quota`) can read what one
//! evaluation — which runs on one thread — has allocated and not freed.
//! std alone, no crate. The HOST installs it, once per program:
//!
//! ```ignore
//! #[global_allocator]
//! static METER: weft_xdm::metered::Counting = weft_xdm::metered::Counting;
//! ```
//!
//! xpath-ffi installs it (the shipped library); a host that does not and
//! sets a ceiling is refused when the evaluation is armed ([`installed`]),
//! never left with a ceiling nothing enforces. Bytes freed on another
//! thread than the one that allocated them are counted where they are
//! freed, so a thread's count can be negative; a ceiling reads the change
//! since its evaluation began.
//!
//! THE ASK (cl plan-0458, decision 735): a ceiling the thread HOLDS
//! ([`hold`], xpath-ir's meter while its evaluation is armed), so that a
//! builtin about to allocate in proportion to its input asks first
//! ([`ask`]) and is refused by name, rather than allocating past the
//! ceiling between two of the meter's reads — or past the host.
//!
//! THE C CLASS AND THE DEADLINE (cl plan-0469, decisions 751 and 752): a
//! helper that allocates or works for a builtin it cannot name — the XML
//! parse, the tree builder, the collation's weights — asks and reads in
//! the name of the builtin RUNNING on the thread ([`Running`], set by
//! xpath-ir's call while a limit is held); and a DEADLINE the thread holds
//! beside the ceiling, which a long builtin's loop reads every
//! [`DUE_EVERY`] iterations ([`due`]), so one call cannot run past it by
//! more than that many iterations.
//!
//! THE TOTALS (cl plan-0600, decision 1013): beside the live count, every
//! allocation this thread has made — its bytes (a reallocation's whole new
//! size, as plan-0592's bench counted them) and their number, never
//! decreased ([`allocated`]). The port's allocation ratchet reads them as
//! CL's perf-ratchet reads instructions: a cell's cost that no clock moves.
//! And the KEY COMPARISONS this thread has made ([`comparisons`]: each
//! op:same-key a map's search makes, each grouping key's comparison with a
//! group's), the work a search does that allocates nothing.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use crate::host::Moment;

thread_local! {
    // const, and Cell has no destructor: no allocation and no teardown, so
    // the allocator may touch it at any point of a thread's life
    static LIVE: Cell<isize> = const { Cell::new(0) };
    // every allocation this thread made: (bytes, allocations) (cl plan-0600)
    static TOTAL: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
    // the key comparisons this thread made (cl plan-0600)
    static COMPARED: Cell<u64> = const { Cell::new(0) };
    // the match patterns this thread tried (cl plan-0645)
    static TRIED: Cell<u64> = const { Cell::new(0) };
    // the ceiling this thread's asks are held to: none (cl plan-0458)
    static CEILING: Cell<Option<Ceiling>> = const { Cell::new(None) };
    // the deadline this thread's long loops read, and the iterations left
    // before the next read (cl plan-0469)
    static DEADLINE: Cell<Option<Moment>> = const { Cell::new(None) };
    static COUNTDOWN: Cell<u32> = const { Cell::new(DUE_EVERY) };
    // the builtin running while a limit is held: (prefix, local), or ("",
    // a door's name)
    static RUNNING: Cell<Option<(&'static str, &'static str)>> = const { Cell::new(None) };
}

fn add(n: isize) {
    let _ = LIVE.try_with(|c| c.set(c.get().wrapping_add(n)));
}

fn made(bytes: usize) {
    let _ = TOTAL.try_with(|t| {
        let (b, n) = t.get();
        t.set((b.wrapping_add(bytes as u64), n.wrapping_add(1)))
    });
}

/// The system's allocator, counting each thread's live bytes.
pub struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc(layout);
        if !p.is_null() {
            add(layout.size() as isize);
            made(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc_zeroed(layout);
        if !p.is_null() {
            add(layout.size() as isize);
            made(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
        add(-(layout.size() as isize));
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = System.realloc(ptr, layout, new_size);
        if !p.is_null() {
            add(new_size as isize - layout.size() as isize);
            made(new_size);
        }
        p
    }
}

/// The bytes this thread has allocated and not freed, as [`Counting`]
/// counts them (0 throughout where it is not installed).
pub fn live() -> isize {
    LIVE.try_with(Cell::get).unwrap_or(0)
}

/// Every allocation this thread has made since it started, as [`Counting`]
/// counts them: (bytes, allocations); (0, 0) throughout where it is not
/// installed. A cell's cost is the difference of two readings.
pub fn allocated() -> (u64, u64) {
    TOTAL.try_with(Cell::get).unwrap_or((0, 0))
}

/// One key comparison made (op:same-key, a grouping key's `eq`) — or one
/// key's class hashed by XMap's index (cl plan-0615): the work a search
/// does that allocates nothing.
#[inline]
pub fn compared() {
    let _ = COMPARED.try_with(|c| c.set(c.get().wrapping_add(1)));
}

/// The key comparisons this thread has made since it started, allocator
/// or none.
pub fn comparisons() -> u64 {
    COMPARED.try_with(Cell::get).unwrap_or(0)
}

/// One match pattern tried against an item (cl plan-0645): the work a
/// template rule's dispatch does for each rule it asks.
#[inline]
pub fn tried() {
    let _ = TRIED.try_with(|c| c.set(c.get().wrapping_add(1)));
}

/// The match patterns this thread has tried since it started.
pub fn tries() -> u64 {
    TRIED.try_with(Cell::get).unwrap_or(0)
}

/// Whether [`Counting`] is the program's allocator: an allocation moves
/// this thread's count (asked once, then remembered).
pub fn installed() -> bool {
    use std::sync::atomic::{AtomicU8, Ordering};
    static KNOWN: AtomicU8 = AtomicU8::new(0);
    match KNOWN.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => {
            let before = live();
            let b = std::hint::black_box(Box::new([0u8; 64]));
            let moved = live() - before >= 64;
            drop(b);
            KNOWN.store(if moved { 1 } else { 2 }, Ordering::Relaxed);
            moved
        }
    }
}

/// A memory ceiling's name, first in its refusal's message (xpath-ir's
/// `ctx::QUOTA_MEMORY`).
pub const QUOTA_MEMORY: &str = "quota-memory";

/// A ceiling on this thread's live bytes: BYTES above BASE, the count when
/// it was set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ceiling {
    pub base: isize,
    pub bytes: u64,
}

impl Ceiling {
    /// The live count past which an ask is refused.
    pub fn top(&self) -> isize {
        self.base.saturating_add(self.bytes.min(isize::MAX as u64) as isize)
    }
}

/// Hold this thread's asks to CEILING (None: no ceiling); the ceiling it
/// replaces returned, for the holder to restore.
pub fn hold(ceiling: Option<Ceiling>) -> Option<Ceiling> {
    CEILING.try_with(|c| c.replace(ceiling)).unwrap_or(None)
}

/// The ceiling this thread holds, if any.
pub fn held() -> Option<Ceiling> {
    CEILING.try_with(Cell::get).unwrap_or(None)
}

/// Ask for BYTES before allocating them, for WHAT (the builtin's name):
/// refused XPDY0130 (XPath 3.1 §2.3.1's implementation-dependent limit),
/// `quota-memory: WHAT asks for …', when this thread's live bytes and
/// BYTES would pass the ceiling it holds. No ceiling held: a thread-local
/// read and a branch.
#[inline]
pub fn ask(bytes: usize, what: &str) -> Result<(), crate::error::XdmError> {
    match held() {
        None => Ok(()),
        Some(c) => refuse_past(c, bytes, || what.to_string()),
    }
}

/// [`ask`] in the name of the builtin running ([`Running`]), or of
/// DOOR when none is: what a helper that serves several builtins asks
/// with (cl plan-0469).
#[inline]
pub fn ask_running(bytes: usize, door: &str) -> Result<(), crate::error::XdmError> {
    match held() {
        None => Ok(()),
        Some(c) => refuse_past(c, bytes, || running(door)),
    }
}

fn refuse_past(c: Ceiling, bytes: usize, what: impl FnOnce() -> String) -> Result<(), crate::error::XdmError> {
    let now = live();
    if now.saturating_add(bytes.min(isize::MAX as usize) as isize) <= c.top() {
        return Ok(());
    }
    let held = now.wrapping_sub(c.base);
    Err(crate::error::XdmError::new("XPDY0130", format!("{QUOTA_MEMORY}: {} asks for {bytes} bytes, {held} held, over the ceiling of {}", what(), c.bytes)))
}

/// A deadline's name, first in its refusal's message (xpath-ir's
/// `ctx::QUOTA_DEADLINE`).
pub const QUOTA_DEADLINE: &str = "quota-deadline";

/// Iterations of a long builtin's loop between two reads of the clock
/// (cl plan-0469, decision 752; the record's s2-n.txt): a read costs 14.6
/// ns on the measuring host (Apple silicon), 0.3% of the cheapest long
/// loop's iteration (fn:translate, 1.1 ns a character) at this N, and N of
/// the dearest iterations measured take under a millisecond.
pub const DUE_EVERY: u32 = 4096;

/// Hold this thread's long loops to AT (None: no deadline); the deadline
/// it replaces returned, for the holder to restore.
pub fn hold_deadline(at: Option<Moment>) -> Option<Moment> {
    let _ = COUNTDOWN.try_with(|c| c.set(DUE_EVERY));
    DEADLINE.try_with(|d| d.replace(at)).unwrap_or(None)
}

/// The deadline this thread holds, if any.
pub fn deadline_held() -> Option<Moment> {
    DEADLINE.try_with(Cell::get).unwrap_or(None)
}

/// Whether a ceiling or a deadline is held on this thread: whether the
/// builtin running is worth naming ([`Running`]).
#[inline]
pub fn limited() -> bool {
    held().is_some() || deadline_held().is_some()
}

/// One iteration of a long loop, for WHAT (the builtin's name):
/// [`due_n`] of one.
#[inline]
pub fn due(what: &str) -> Result<(), crate::error::XdmError> {
    due_n(1, what)
}

/// UNITS iterations of a long loop for WHAT: every [`DUE_EVERY`] of them
/// the clock is read, refused XPDY0130 (XPath 3.1 §2.3.1's
/// implementation-dependent limit), `quota-deadline: WHAT …', once the
/// deadline this thread holds has passed. No deadline held: a
/// thread-local countdown and a branch.
#[inline]
pub fn due_n(units: usize, what: &str) -> Result<(), crate::error::XdmError> {
    if counted(units) {
        Ok(())
    } else {
        read_clock(|| what.to_string())
    }
}

/// Characters a per-character loop counts between two calls of [`due_n`]
/// (a local index's test is cheaper than the countdown: cl plan-0469).
pub const STRIDE: usize = 256;

/// [`due_n`] in the name of the builtin running, or of DOOR.
#[inline]
pub fn due_running(units: usize, door: &str) -> Result<(), crate::error::XdmError> {
    if counted(units) {
        Ok(())
    } else {
        read_clock(|| running(door))
    }
}

/// UNITS counted down; false when the countdown is spent (and reset).
#[inline(always)]
fn counted(units: usize) -> bool {
    COUNTDOWN
        .try_with(|c| {
            let left = c.get();
            let u = units.min(u32::MAX as usize) as u32;
            if left > u {
                c.set(left - u);
                true
            } else {
                c.set(DUE_EVERY);
                false
            }
        })
        .unwrap_or(true)
}

#[cold]
#[inline(never)]
fn read_clock(what: impl FnOnce() -> String) -> Result<(), crate::error::XdmError> {
    let Some(at) = deadline_held() else { return Ok(()) };
    // the host's monotonic clock (cl plan-0559)
    let now = crate::host::elapsed();
    if now < at {
        return Ok(());
    }
    let late = now.since(at);
    Err(crate::error::XdmError::new("XPDY0130", format!("{QUOTA_DEADLINE}: {} reads the clock {:.3} ms past the deadline", what(), late.as_secs_f64() * 1e3)))
}

/// The builtin running on this thread while a limit is held, named for
/// the helpers' asks and reads ([`ask_running`], [`due_running`]): set
/// by [`Running::enter`] for as long as the guard lives, the one it
/// replaced restored when it is dropped.
pub struct Running(Option<(&'static str, &'static str)>);

impl Running {
    /// Name PREFIX:LOCAL the builtin running (PREFIX "": LOCAL a door's
    /// name, such as `a node constructor').
    pub fn enter(prefix: &'static str, local: &'static str) -> Running {
        Running(RUNNING.try_with(|r| r.replace(Some((prefix, local)))).unwrap_or(None))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = RUNNING.try_with(|r| r.set(self.0));
    }
}

/// The running builtin's name, or DOOR when none is running.
pub fn running(door: &str) -> String {
    match RUNNING.try_with(Cell::get).unwrap_or(None) {
        Some(("", local)) => local.to_string(),
        Some((prefix, local)) => format!("{prefix}:{local}"),
        None => door.to_string(),
    }
}
