//! cl plan-0559: the kernel's host (weft_xdm::host), each hook driven by a cell
//! on every tier — natively, on wasm32-wasip1 and on a page's
//! wasm32-unknown-unknown — under a host the cell installs: a resolver that
//! refuses and records what it is asked, a resolver that supplies, a fixed
//! clock, a clock that ticks, an environment.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use weft_xdm::arena::TreeArena;
use weft_xdm::host::{with_host, Host, Moment, Now};
use weft_xdm::rt::{self, Item};
use weft_xdm::{AtomicValue, Document};

/// A host whose resolver answers FILES (by location) and refuses the rest
/// with REFUSAL, recording every location asked; whose clock reads
/// SECONDS (TICK more each reading) in TZ; whose environment is VARS.
#[derive(Default)]
struct Cell {
    files: HashMap<String, String>,
    asked: Mutex<Vec<String>>,
    seconds: Mutex<i64>,
    tick: i64,
    tz: i16,
    vars: HashMap<String, String>,
}

const REFUSAL: &str = "the cell's resolver refuses";

impl Host for Cell {
    fn read(&self, location: &str) -> Result<Vec<u8>, String> {
        self.asked.lock().unwrap().push(location.to_string());
        self.files.get(location).map(|t| t.as_bytes().to_vec()).ok_or_else(|| REFUSAL.to_string())
    }
    fn canonical(&self, location: &str) -> Option<String> {
        Some(format!("/canonical{location}"))
    }
    fn now(&self) -> Now {
        let mut s = self.seconds.lock().unwrap();
        let now = Now { unix_seconds: *s, implicit_timezone: self.tz };
        *s += self.tick;
        now
    }
    fn elapsed(&self) -> Moment {
        Moment(0)
    }
    fn var(&self, name: &str) -> Option<String> {
        self.vars.get(name).cloned()
    }
    // the target's own recursion strategy: natively a thread
    fn deep(&self, name: &str, bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()> {
        weft_xdm::host::target_host().deep(name, bytes, body)
    }
    fn descent_bound(&self) -> Option<usize> {
        None
    }
}

fn atomic(seq: Vec<Item<'_>>) -> AtomicValue {
    match seq.into_iter().next() {
        Some(Item::Atomic(a)) => a,
        other => panic!("not one atomic value: {other:?}"),
    }
}

fn now_lexical() -> String {
    atomic(rt::fn_current_datetime()).string_value()
}

#[test]
fn a_resolver_that_refuses_is_the_documents_refusal() {
    let host = Arc::new(Cell::default());
    let arena = TreeArena::new();
    let r = with_host(host.clone(), || rt::load_document("/cell/source.xml", &arena).map(|_| ()));
    let e = r.unwrap_err();
    assert_eq!(e.code, "FODC0002");
    assert!(e.message.contains(REFUSAL), "{}", e.message);
    let uris = [Item::Atomic(AtomicValue::string("other.xml"))];
    let pool = Default::default();
    let r = with_host(host.clone(), || rt::document(&arena, &pool, &uris, "/cell", |d| d).map(|_| ()));
    let e = r.unwrap_err();
    assert_eq!(e.code, "FODC0002");
    assert!(e.message.contains(REFUSAL), "{}", e.message);
    assert_eq!(*host.asked.lock().unwrap(), ["/cell/source.xml", "/cell/other.xml"]);
}

#[test]
fn a_dtds_external_entity_is_asked_of_the_resolver() {
    let doc = "<!DOCTYPE a [<!ENTITY x SYSTEM \"e.ent\">]><a>&x;</a>";
    // supplied: the entity's text is the resolver's
    let supplying = Arc::new(Cell { files: HashMap::from([("/cell/e.ent".to_string(), "SUPPLIED".to_string())]), ..Cell::default() });
    let r = with_host(supplying.clone(), || weft_xdm::dtd::with_file_system(|| Document::parse_at(doc, "/cell/doc.xml").map(|d| d.root_ref().string_value())));
    assert_eq!(r.map_err(|e| e.code), Ok("SUPPLIED".to_string()));
    assert_eq!(*supplying.asked.lock().unwrap(), ["/cell/e.ent"]);
    // refused: asked, and the file system's absence answered as before
    let refusing = Arc::new(Cell::default());
    let refused = with_host(refusing.clone(), || weft_xdm::dtd::with_file_system(|| Document::parse_at(doc, "/cell/doc.xml").map(|d| d.root_ref().string_value())));
    assert_eq!(*refusing.asked.lock().unwrap(), ["/cell/e.ent"]);
    // the file system not opened: the host is never asked (cl plan-0442's FODC0016)
    let closed = Arc::new(Cell::default());
    let r = with_host(closed.clone(), || Document::parse_at(doc, "/cell/doc.xml").map(|d| d.root_ref().string_value()));
    assert_eq!(r.map_err(|e| e.code), Err("FODC0016".to_string()));
    assert!(closed.asked.lock().unwrap().is_empty());
    println!("0559 a refused external entity under the opened file system: {:?}", refused.map_err(|e| (e.code, e.message)));
}

#[test]
fn a_fixed_clock_is_the_current_instant_and_the_implicit_timezone() {
    let utc = Arc::new(Cell { seconds: Mutex::new(1_000_000_000), ..Cell::default() });
    let east = Arc::new(Cell { seconds: Mutex::new(1_000_000_000), tz: 600, ..Cell::default() });
    let (a, tz_a) = with_host(utc, || {
        rt::current_datetime_reset();
        (now_lexical(), rt::implicit_timezone_minutes())
    });
    assert_eq!((a.as_str(), tz_a), ("2001-09-09T01:46:40Z", 0));
    let (b, tz_b) = with_host(east, || {
        rt::current_datetime_reset();
        (now_lexical(), rt::implicit_timezone_minutes())
    });
    assert_eq!((b.as_str(), tz_b), ("2001-09-09T11:46:40+10:00", 600));
    rt::current_datetime_reset();
}

#[test]
fn a_ticking_clock_is_read_once_until_the_pin_is_reset() {
    let ticking = Arc::new(Cell { seconds: Mutex::new(0), tick: 3600, ..Cell::default() });
    let (first, second, after) = with_host(ticking.clone(), || {
        rt::current_datetime_reset();
        let first = now_lexical();
        let second = now_lexical();
        rt::current_datetime_reset();
        (first, second, now_lexical())
    });
    assert_eq!(first, second, "one instant until the pin is reset (F&O 3.1 §15.4)");
    assert_ne!(first, after);
    rt::current_datetime_reset();
}

#[test]
fn the_environment_names_the_ratchets_instant() {
    let host = Arc::new(Cell { vars: HashMap::from([("XDM_CURRENT_DATETIME".to_string(), "2000-01-01T00:00:00Z".to_string())]), ..Cell::default() });
    let at = with_host(host, || {
        rt::current_datetime_reset();
        now_lexical()
    });
    assert_eq!(at, "2000-01-01T00:00:00Z");
    rt::current_datetime_reset();
}

#[test]
fn the_host_is_carried_into_the_recursion_strategys_stack() {
    let host = Arc::new(Cell { vars: HashMap::from([("CELL".to_string(), "carried".to_string())]), ..Cell::default() });
    let (seen, own) = with_host(host, || weft_xdm::host::deep("cell", 1 << 20, |own| (weft_xdm::host::var("CELL"), own)).unwrap());
    assert_eq!(seen.as_deref(), Some("carried"));
    // a thread of its own where the target has threads, the caller's
    // stack where it has none (wasm32-wasip1, a page)
    assert_eq!(own, cfg!(not(target_family = "wasm")));
    assert_eq!(weft_xdm::host::installed().is_none(), true, "the cell's host uninstalled after");
}
