//! cl plan-0536 (decision 935; cl plan-0559 R1): the kernel's clock pin —
//! the instant and the implicit timezone pinned together (cl plan-0559) — is
//! RESET per query: a new query reads a new instant, and within one query
//! it stays stable (F&O 3.1 §15.4 asks stability within a query only). A
//! host whose clock ticks an hour at each reading, every query on the
//! caller's thread (Plan::evaluate: no recursion strategy's thread, so no
//! fresh thread-local pin natively either). K1: two queries in one host see
//! different instants; K2: one query's repeated reads agree. CLOCK_0536_CELLS
//! set prints them (the record's measurements).

use std::sync::{Arc, Mutex};
use xdm::host::{with_host, Host, Moment, Now};
use xdm::rt::Item;
use weft_xpath_ir::ir::Ir;
use weft_xpath_ir::json;
use weft_xpath_ir::plan::{compile, StaticContext};

/// A clock at SECONDS, TICK more at each reading, in UTC; the rest the
/// target's own host.
struct Ticking {
    seconds: Mutex<i64>,
    tick: i64,
}

impl Host for Ticking {
    fn read(&self, location: &str) -> Result<Vec<u8>, String> {
        xdm::host::target_host().read(location)
    }
    fn canonical(&self, location: &str) -> Option<String> {
        xdm::host::target_host().canonical(location)
    }
    fn now(&self) -> Now {
        let mut s = self.seconds.lock().unwrap();
        let now = Now { unix_seconds: *s, implicit_timezone: 0 };
        *s += self.tick;
        now
    }
    fn elapsed(&self) -> Moment {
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
}

fn ticking() -> Arc<Ticking> {
    Arc::new(Ticking { seconds: Mutex::new(0), tick: 3600 })
}

/// One query of IR (the CL parser's JSON), its value's string.
fn query(ir: &str) -> String {
    let plan = compile(&Ir::decode(&json::parse(ir).unwrap()).unwrap(), &StaticContext::default()).unwrap();
    match plan.evaluate(None).unwrap().as_slice() {
        [Item::Atomic(a)] => a.string_value(),
        other => panic!("not one atomic value: {other:?}"),
    }
}

/// string(current-dateTime())
const NOW: &str = r#"{"h":"call","ns":"fn","name":"string","a":[{"h":"call","ns":"fn","name":"current-dateTime","a":[]}]}"#;

/// string(current-dateTime()) || ' ' || string(current-dateTime()) || ' ' || string(implicit-timezone())
const TWICE: &str = r#"{"h":"call","ns":"fn","name":"concat","a":[{"h":"call","ns":"fn","name":"string","a":[{"h":"call","ns":"fn","name":"current-dateTime","a":[]}]},{"h":"literal","a":[" "]},{"h":"call","ns":"fn","name":"string","a":[{"h":"call","ns":"fn","name":"current-dateTime","a":[]}]},{"h":"literal","a":[" "]},{"h":"call","ns":"fn","name":"string","a":[{"h":"call","ns":"fn","name":"implicit-timezone","a":[]}]}]}"#;

/// K1's two queries and K2's one, under one ticking host, the pin reset
/// once before the first only.
fn measured() -> (String, String, String) {
    with_host(ticking(), || {
        xdm::rt::current_datetime_reset();
        let (a, b, c) = (query(NOW), query(NOW), query(TWICE));
        xdm::rt::current_datetime_reset();
        (a, b, c)
    })
}

#[test]
fn cells() {
    if std::env::var("CLOCK_0536_CELLS").is_err() {
        eprintln!("skipped: CLOCK_0536_CELLS prints the cells (cl plan-0536's measurements)");
        return;
    }
    let (a, b, c) = measured();
    println!();
    println!("K1 two queries\tfirst {a}\tsecond {b}");
    println!("K2 one query's reads\t{c}");
}

/// THE PINS (decision 935): two queries, two instants; one query, one.
#[test]
fn each_query_reads_a_new_instant_and_keeps_it() {
    let (a, b, c) = measured();
    assert_ne!(a, b, "K1: a new query reads a new instant");
    let reads: Vec<&str> = c.split(' ').collect();
    assert_eq!(reads[0], reads[1], "K2: one query's reads agree (F&O 3.1 §15.4)");
    assert_eq!(reads[2], "PT0S");
}
