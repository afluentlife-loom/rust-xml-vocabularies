//! cl plan-0559: the kernel's host seen through an evaluation, on every
//! tier — the clock's implicit timezone in fn:implicit-timezone and in a
//! comparison of values that carry none (F&O 3.1 §15.6), one instant per
//! query from a clock that ticks (F&O 3.1 §15.3), the monotonic clock
//! as the deadline's, the host carried into
//! the parser's stack, and the bounds a page's host sets on the descent
//! and on the IR it reads (xdm::host::PAGE_DESCENT, PAGE_NESTING).

use std::sync::{Arc, Mutex};
use xdm::host::{with_host, Host, Moment, Now, PAGE_DESCENT, PAGE_NESTING};
use weft_xpath_ir::xquery::evaluate_text_message;

/// A clock at SECONDS (TICK more each reading) in TZ, a monotonic clock
/// an hour on at each reading when JUMPING, and a descent bound of BOUND;
/// the rest is the target's own host.
struct Cell {
    seconds: Mutex<i64>,
    tick: i64,
    tz: i16,
    bound: Option<usize>,
    jumping: Option<Mutex<u64>>,
}

impl Cell {
    fn clock(seconds: i64, tick: i64, tz: i16) -> Arc<Cell> {
        Arc::new(Cell { seconds: Mutex::new(seconds), tick, tz, bound: None, jumping: None })
    }
    fn bounded() -> Arc<Cell> {
        Arc::new(Cell { seconds: Mutex::new(0), tick: 0, tz: 0, bound: Some(PAGE_DESCENT), jumping: None })
    }
    fn jumping() -> Arc<Cell> {
        Arc::new(Cell { seconds: Mutex::new(0), tick: 0, tz: 0, bound: None, jumping: Some(Mutex::new(0)) })
    }
}

impl Host for Cell {
    fn read(&self, location: &str) -> Result<Vec<u8>, String> {
        xdm::host::target_host().read(location)
    }
    fn canonical(&self, location: &str) -> Option<String> {
        xdm::host::target_host().canonical(location)
    }
    fn now(&self) -> Now {
        let mut s = self.seconds.lock().unwrap();
        let now = Now { unix_seconds: *s, implicit_timezone: self.tz };
        *s += self.tick;
        now
    }
    fn elapsed(&self) -> Moment {
        match &self.jumping {
            Some(m) => {
                let mut at = m.lock().unwrap();
                *at += 3_600_000_000_000;
                Moment(*at)
            }
            None => xdm::host::target_host().elapsed(),
        }
    }
    fn var(&self, name: &str) -> Option<String> {
        xdm::host::target_host().var(name)
    }
    fn deep(&self, name: &str, bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()> {
        xdm::host::target_host().deep(name, bytes, body)
    }
    fn descent_bound(&self) -> Option<usize> {
        self.bound
    }
}

/// TEXT evaluated under HOST, the clock's pin reset first (on a target with
/// no threads the evaluation shares the caller's pin).
fn under(host: Arc<Cell>, text: &str) -> Result<String, String> {
    with_host(host, || {
        xdm::rt::current_datetime_reset();
        let r = evaluate_text_message(text, false);
        xdm::rt::current_datetime_reset();
        r
    })
}

#[test]
fn the_clocks_implicit_timezone_is_the_evaluations() {
    let east = || Cell::clock(1_000_000_000, 0, 600);
    assert_eq!(under(east(), "implicit-timezone()").as_deref(), Ok("PT10H"));
    assert_eq!(under(east(), "string(current-dateTime())").as_deref(), Ok("2001-09-09T11:46:40+10:00"));
    // a time with no timezone is in the implicit one (F&O 3.1 §9.4.7)
    assert_eq!(under(east(), "xs:time('10:00:00') eq xs:time('00:00:00Z')").as_deref(), Ok("true"));
    assert_eq!(under(Cell::clock(1_000_000_000, 0, 0), "xs:time('10:00:00') eq xs:time('00:00:00Z')").as_deref(), Ok("false"));
    assert_eq!(under(Cell::clock(1_000_000_000, 0, 0), "implicit-timezone()").as_deref(), Ok("PT0S"));
}

#[test]
fn a_ticking_clock_answers_one_instant_within_a_query() {
    let r = under(Cell::clock(0, 3600, 0), "current-dateTime() eq current-dateTime() and current-time() eq current-dateTime() cast as xs:time");
    assert_eq!(r.as_deref(), Ok("true"));
}

#[test]
fn the_host_answers_inside_the_parsers_stack() {
    // natively the evaluation runs on the recursion strategy's thread: the
    // clock seen there is the cell's, carried in
    assert_eq!(under(Cell::clock(0, 0, 0), "string(current-dateTime())").as_deref(), Ok("1970-01-01T00:00:00Z"));
}

#[test]
fn the_monotonic_clock_is_the_deadlines() {
    // an hour passes at each reading: the deadline of a minute is past at
    // the meter's first look, and refused by name
    let quota = weft_xpath_ir::ctx::Quota { deadline: Some(std::time::Duration::from_secs(60)), ..Default::default() };
    let r = with_host(Cell::jumping(), || weft_xpath_ir::xquery::evaluate_text_message_limited("count((1 to 100000) ! (. + 1))", false, quota));
    assert!(matches!(&r, Err(m) if m.starts_with("XPDY0130")), "{r:?}");
    // the target's clock, the same text: no deadline passes
    assert_eq!(weft_xpath_ir::xquery::evaluate_text_message_limited("count((1 to 100000) ! (. + 1))", false, quota).as_deref(), Ok("100000"));
}

fn nested(n: usize, open: &str, close: &str) -> String {
    format!("{}1{}", open.repeat(n), close.repeat(n))
}

#[test]
fn a_page_bounds_the_descent_and_the_ir_by_name() {
    // 40 parentheses descend 1,070 productions; 700 `+ 1' nest the IR 701 deep
    let deep = nested(40, "(", ")");
    let chain = format!("1{}", " + 1".repeat(700));
    let r = under(Cell::bounded(), &deep);
    assert_eq!(r, Err("XPST0003".to_string()));
    let r = under(Cell::bounded(), &chain);
    assert_eq!(r, Err("XPST0003".to_string()));
    let read = weft_xpath_ir::parse::read_here(&chain, weft_xpath_ir::parse::ReadOptions { mode: weft_xpath_ir::parse::peg::Mode::XQuery, xml11: false, v40: false, update: false });
    // the refusal names its bound
    let refused = with_host(Cell::bounded(), || weft_xpath_ir::parse::read_here(&deep, weft_xpath_ir::parse::ReadOptions { mode: weft_xpath_ir::parse::peg::Mode::XQuery, xml11: false, v40: false, update: false }));
    assert!(matches!(&refused, Err(e) if e.code == "XPST0003" && e.message.contains(&format!("passed {PAGE_DESCENT} productions"))), "{refused:?}");
    let refused = with_host(Cell::bounded(), || weft_xpath_ir::parse::read_here(&chain, weft_xpath_ir::parse::ReadOptions { mode: weft_xpath_ir::parse::peg::Mode::XQuery, xml11: false, v40: false, update: false }));
    assert!(matches!(&refused, Err(e) if e.code == "XPST0003" && e.message.contains(&format!("past {PAGE_NESTING}"))), "{refused:?}");
    // the target's own host: no bound where the descent has a thread's
    // stack; a page's bounds both
    if xdm::host::target_host().descent_bound().is_none() {
        assert!(read.is_ok(), "{:?}", read.err());
        assert_eq!(under(Cell::clock(0, 0, 0), &deep).as_deref(), Ok("1"));
        assert_eq!(under(Cell::clock(0, 0, 0), &chain).as_deref(), Ok("701"));
    } else {
        assert!(read.is_err());
    }
    // a text within both bounds reads under them
    assert_eq!(under(Cell::bounded(), &nested(30, "(", ")")).as_deref(), Ok("1"));
    assert_eq!(under(Cell::bounded(), &format!("1{}", " + 1".repeat(500))).as_deref(), Ok("501"));
}
