//! cl plan-0458 (decision 735): the amplifiers' H CELLS — one call that
//! would take more memory than its host has, from an input under the
//! evaluation's ceiling. This program's allocator is xdm's counting one
//! and, when QUOTA_0458_HOST names a byte count, a HOST of that size: an
//! allocation that would take the evaluating thread's live bytes past it
//! fails, and Rust's allocation-failure handler aborts the process, as a
//! device that runs out does — so a cell that would take a host's memory
//! is measured without taking this machine's. Each cell runs alone, in a
//! process of its own (QUOTA_0458_CELL=H… under /usr/bin/time -l, a
//! release build); unset, it skips. The PINS below run in every tier.

use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};
use xdm::metered::Counting;
use weft_xpath_ir::ctx::{Meter, Quota};
use weft_xpath_ir::xquery::evaluate_text_message_limited;

/// The host's size in bytes (usize::MAX: none).
static HOST: AtomicUsize = AtomicUsize::new(usize::MAX);

struct Host;

fn past_the_host(more: usize) -> bool {
    let host = HOST.load(Ordering::Relaxed);
    host != usize::MAX && xdm::metered::live().saturating_add(more as isize) > host as isize
}

unsafe impl GlobalAlloc for Host {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if past_the_host(layout.size()) {
            return std::ptr::null_mut();
        }
        Counting.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if past_the_host(layout.size()) {
            return std::ptr::null_mut();
        }
        Counting.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        Counting.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size > layout.size() && past_the_host(new_size - layout.size()) {
            return std::ptr::null_mut();
        }
        Counting.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static METER: Host = Host;

/// A thousand-character string, a million, and twenty million, built
/// under the ceiling; and twenty million commas.
const PROLOG: &str = "declare variable $n external := 100000000; \
    declare variable $k := string-join(replicate('x', 1000)); \
    declare variable $million := string-join(replicate($k, 1000)); \
    declare variable $twenty := string-join(replicate($k, 20000)); \
    declare variable $commas := string-join(replicate(string-join(replicate(',', 1000)), 20000)); ";

fn cell(which: &str) -> Option<(&'static str, String)> {
    Some(match which {
        "H1" => ("fn:replicate", "count(replicate('x', $n))".into()),
        "H2" => ("fn:string-join", "string-length(string-join(replicate('', $n idiv 1000), string-join(replicate('x', 10000))))".into()),
        "H3" => ("fn:characters", "count(characters($twenty))".into()),
        "H4" => ("fn:graphemes", "count(graphemes($twenty))".into()),
        "H5" => ("fn:string-to-codepoints", "count(string-to-codepoints($twenty))".into()),
        "H6" => ("fn:tokenize", "count(tokenize($commas, ','))".into()),
        "H7" => ("fn:replace", "string-length(replace($k, 'x', $million))".into()),
        "H8" => ("fn:serialize", "string-length(serialize(replicate($million, 1000)))".into()),
        "H9" => ("fn:analyze-string", "count(analyze-string($twenty, 'x')/*)".into()),
        // a constant: the planner's fold evaluates it as it compiles
        "HF" => ("fn:replicate", "count(replicate('x', 100000000))".into()),
        _ => return None,
    })
}

#[test]
fn cells() {
    let Ok(which) = std::env::var("QUOTA_0458_CELL") else {
        eprintln!("skipped: QUOTA_0458_CELL names the cell (cl plan-0458's measurements)");
        return;
    };
    if let Ok(h) = std::env::var("QUOTA_0458_HOST") {
        HOST.store(h.parse().expect("QUOTA_0458_HOST: bytes"), Ordering::Relaxed);
    }
    let ceiling: Option<u64> = std::env::var("QUOTA_0458_CEILING").ok().map(|c| c.parse().expect("QUOTA_0458_CEILING: bytes"));
    let (name, text) = cell(&which).unwrap_or_else(|| panic!("no cell {which}"));
    let t = xdm::host::elapsed();
    let r = evaluate_text_message_limited(&format!("{PROLOG}{text}"), true, Quota { memory: ceiling, ..Quota::default() });
    let shown = match &r {
        Ok(v) => format!("value {v:.80}"),
        Err(e) => format!("error {e:.240}"),
    };
    println!("H {which} {name}\tceiling {ceiling:?}\t{shown}\t{} ms", xdm::host::elapsed().since(t).as_millis());
}

#[test]
fn no_limit_is_set_by_default() {
    // decision 734: the code's defaults stay unlimited; a device's limits
    // are its host's, set only after the bands are run on that device
    assert_eq!(Quota::default(), Quota { steps: None, deadline: None, memory: None, stack: None });
    assert_eq!(xdm::metered::held(), None);
}

#[test]
fn a_caught_refusal_is_still_refused() {
    let text = "declare variable $n external := 100000; try { count(replicate(1, $n)) } catch * { 'caught' }";
    // the catch clause's own step is refused: the meter remembers
    let r = evaluate_text_message_limited(text, true, Quota { memory: Some(1 << 20), ..Quota::default() });
    assert!(matches!(&r, Err(m) if m.starts_with("XPDY0130 quota-memory: ")), "{r:?}");
    assert_eq!(evaluate_text_message_limited(text, true, Quota::default()).as_deref(), Ok("100000"));
}

#[test]
fn an_inner_ceiling_never_loosens_an_outer_one() {
    let outer = Meter::default();
    outer.arm(Quota { memory: Some(1 << 20), ..Quota::default() }).unwrap();
    let held = xdm::metered::held().expect("the outer ceiling held");
    {
        let looser = Meter::default();
        looser.arm(Quota { memory: Some(1 << 30), ..Quota::default() }).unwrap();
        assert_eq!(xdm::metered::held(), Some(held));
    }
    {
        let tighter = Meter::default();
        tighter.arm(Quota { memory: Some(1 << 10), ..Quota::default() }).unwrap();
        assert!(xdm::metered::held().unwrap().top() < held.top());
        assert!(tighter.ask(4 << 10, "a test").is_err());
    }
    assert_eq!(xdm::metered::held(), Some(held));
    // an unlimited inner evaluation leaves the outer ceiling held
    Meter::default().arm(Quota::default()).unwrap();
    assert_eq!(xdm::metered::held(), Some(held));
    drop(outer);
    assert_eq!(xdm::metered::held(), None);
}

#[test]
fn a_constant_folded_past_its_ceiling_is_evaluated_under_the_quota() {
    // a million items, past the fold's 16 MiB on a 32-bit target too: left
    // for the evaluation, whose ceiling refuses it by name
    let text = "count(replicate('x', 1000000))";
    let r = evaluate_text_message_limited(text, true, Quota { memory: Some(1 << 20), ..Quota::default() });
    assert!(matches!(&r, Err(m) if m.starts_with("XPDY0130 quota-memory: fn:replicate asks for ")), "{r:?}");
    assert_eq!(evaluate_text_message_limited(text, true, Quota::default()).as_deref(), Ok("1000000"));
}

#[test]
fn a_range_past_the_kernels_limit_is_the_kernels_to_refuse() {
    // the kernel's own limit allocates nothing, so it speaks before the
    // ceiling's ask (a not-yet in the bands, not a quota's failure)
    let r = evaluate_text_message_limited("declare variable $n external := 100000000000; count(1 to $n)", true, Quota { memory: Some(1 << 20), ..Quota::default() });
    assert!(matches!(&r, Err(m) if m.starts_with("XPDY0130 a range beyond the materialization limit")), "{r:?}");
}
