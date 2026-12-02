//! cl plan-0445 (decision 717(c); cl plan-0433 R4): the evaluation's meter
//! (ctx::Meter) against the host's Quota — unarmed it refuses nothing;
//! armed, each limit reached is XPDY0130 led by its name, and every later
//! step is refused too, so no try/catch outlives it. This test's program
//! does not install xdm's counting allocator, so a memory ceiling is
//! refused when it is armed.

use weft_xpath_ir::ctx::{quota_of, Meter, Quota, CHECK_EVERY, QUOTA_CODE, QUOTA_STEPS};
use weft_xpath_ir::xquery::evaluate_text_message_limited;

#[test]
fn unarmed_the_meter_refuses_nothing() {
    let m = Meter::default();
    for _ in 0..10_000 {
        m.tick().unwrap();
    }
    assert_eq!(m.steps(), 10_000);
    assert_eq!(m.tripped(), None);
}

#[test]
fn a_budget_of_n_allows_n_steps_and_refuses_every_one_after() {
    for n in [0, 1, 5, CHECK_EVERY - 1, CHECK_EVERY, CHECK_EVERY + 1, 5_000] {
        let m = Meter::default();
        m.arm(Quota { steps: Some(n), deadline: Some(std::time::Duration::from_secs(3600)), ..Quota::default() }).unwrap();
        for i in 0..n {
            m.tick().unwrap_or_else(|e| panic!("budget {n}: step {} refused: {e:?}", i + 1));
        }
        let e = m.tick().unwrap_err();
        assert_eq!((e.code.as_str(), quota_of(&e)), (QUOTA_CODE, Some(QUOTA_STEPS)), "budget {n}");
        assert_eq!(m.steps(), n, "budget {n}");
        assert!(m.tick().is_err() && m.tick().is_err(), "budget {n}: a later step answered");
        assert_eq!(m.tripped(), Some(QUOTA_STEPS));
    }
}

#[test]
fn a_ceiling_nothing_meters_is_refused_when_armed() {
    let m = Meter::default();
    let e = m.arm(Quota { memory: Some(1 << 20), ..Quota::default() }).unwrap_err();
    assert!(e.starts_with("quota-memory:"), "{e}");
}

#[test]
fn no_try_catch_outlives_a_quota() {
    let q = Quota { steps: Some(1_000), ..Quota::default() };
    let r = evaluate_text_message_limited("try { count(for $i in 1 to 100, $j in 1 to 100 return $j) } catch * { 'caught' }", false, q);
    assert!(matches!(&r, Err(m) if m.starts_with("XPDY0130 quota-steps:")), "{r:?}");
    // and with none, the query's own answer
    assert_eq!(evaluate_text_message_limited("try { count(for $i in 1 to 100, $j in 1 to 100 return $j) } catch * { 'caught' }", false, Quota::default()).as_deref(), Ok("10000"));
}

#[test]
fn a_constant_too_costly_to_fold_is_evaluated_under_the_quota() {
    // folded at compile time it would be one step; past the fold's budget
    // it is left for the evaluation, and the host's quota holds its work
    let q = Quota { steps: Some(1_000), ..Quota::default() };
    let r = evaluate_text_message_limited("string-length(string-join((1 to 1000000) ! 'x'))", false, q);
    assert!(matches!(&r, Err(m) if m.starts_with("XPDY0130 quota-steps:")), "{r:?}");
    // a cheap one is still folded: one step
    assert_eq!(evaluate_text_message_limited("string-length(string-join((1 to 100) ! 'x'))", false, Quota { steps: Some(3), ..Quota::default() }).as_deref(), Ok("100"));
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "the caller's stack, whose size wasm32-wasip1 sets: a recursion traps before a ceiling below it means anything")]
fn a_catch_after_the_stack_unwinds_is_refused_too() {
    // the stack is shallow again once the recursion unwinds into the
    // catch: only the meter's memory of the refusal holds it
    let q = Quota { stack: Some(weft_xpath_ir::ctx::StackLimit { top: 0, bytes: 1 << 20 }), ..Quota::default() };
    let deep = "try { let $f := function($f, $n) { if ($n eq 0) then 0 else 1 + $f($f, $n - 1) } return $f($f, 100000) } catch * { 'caught' }";
    // under a host that sets no recursion bound: on a page the page's own
    // (xdm::host::PAGE_RECURSION, cl plan-0627) refuses the recursion first,
    // a dynamic error the catch catches, before the quota is reached
    let r = xdm::host::with_host(std::sync::Arc::new(Unbounded), || evaluate_text_message_limited(deep, false, q));
    assert!(matches!(&r, Err(m) if m.starts_with("XPDY0130 quota-stack:")), "{r:?}");
}

/// The target's own host with no recursion bound (cl plan-0627).
struct Unbounded;

impl xdm::host::Host for Unbounded {
    fn read(&self, location: &str) -> Result<Vec<u8>, String> {
        xdm::host::target_host().read(location)
    }
    fn canonical(&self, location: &str) -> Option<String> {
        xdm::host::target_host().canonical(location)
    }
    fn now(&self) -> xdm::host::Now {
        xdm::host::target_host().now()
    }
    fn elapsed(&self) -> xdm::host::Moment {
        xdm::host::target_host().elapsed()
    }
    fn var(&self, name: &str) -> Option<String> {
        xdm::host::target_host().var(name)
    }
    fn deep(&self, name: &str, bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()> {
        xdm::host::target_host().deep(name, bytes, body)
    }
    fn descent_bound(&self) -> Option<usize> {
        xdm::host::target_host().descent_bound()
    }
    fn recursion_bound(&self) -> Option<usize> {
        None
    }
}
