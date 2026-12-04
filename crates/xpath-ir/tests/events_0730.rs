//! What a consumer of a run is told, and when (cl plan-0730, decision 1253;
//! [`run_observed`]): the result's structure as events while the source is
//! still being read, held to the end only where the serialization needs the
//! whole tree (indent); a completion per result document, never before its
//! last part; progress only when asked for, monotone, ending at the source's
//! size; a raw result's items.

use std::cell::{Cell, RefCell};
use std::io::Read;
use std::rc::Rc;
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::transform::{run, run_observed, strip, Invocation, Observer, Stream};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::events::{Complete, EventSink, Progress};
use xdm::rt::Item;
use xdm::tree::QName;
use xdm::Document;

struct Nothing;

impl Resources for Nothing {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

struct One(String);

impl DocSource for One {
    fn path_of(&self, uri: &str) -> Option<String> {
        Some(uri.to_string())
    }
    fn bytes(&self, _path: &str) -> Option<&[u8]> {
        Some(self.0.as_bytes())
    }
}

/// A source whose bytes read so far the test can see.
struct Watched(std::io::Cursor<Vec<u8>>, Rc<Cell<u64>>);

impl Read for Watched {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let m = out.len().min(512);
        let n = self.0.read(&mut out[..m])?;
        self.1.set(self.1.get() + n as u64);
        Ok(n)
    }
}

/// What happened, in order: `E start NAME @BYTES-READ`, `P TEXT` (a text
/// part), `C HREF EVENTS BYTES` (a completion), `G IN EVENTS BYTES` (progress).
type Log = Rc<RefCell<Vec<String>>>;

struct Logged(Log, Rc<Cell<u64>>);

impl EventSink for Logged {
    fn start_element(&mut self, name: &QName, _: &[(Rc<str>, Rc<str>)]) {
        self.0.borrow_mut().push(format!("E {} @{}", name.local, self.1.get()));
    }
    fn item(&mut self, value: &str) {
        self.0.borrow_mut().push(format!("I {value}"));
    }
    fn complete(&mut self, c: &Complete) {
        self.0.borrow_mut().push(format!("C {} {} {:?} {}", c.href, c.events, c.bytes, c.method));
    }
    fn progress(&mut self, p: &Progress) {
        self.0.borrow_mut().push(format!("G {} {} {}", p.input_bytes, p.output_events, p.output_bytes));
    }
}

fn sheet(output: &str, body: &str) -> String {
    format!("<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' exclude-result-prefixes='#all'><xsl:output omit-xml-declaration='yes' {output}/><xsl:mode streamable='yes'/>{body}</xsl:stylesheet>")
}

fn records(n: usize) -> String {
    format!("<r>{}</r>", (1..=n).map(|k| format!("<i n='{k}'{}/>", if k % 500 == 0 { " flag='1'" } else { "" })).collect::<String>())
}

const BODY: &str = "<xsl:template match='/'><out><xsl:apply-templates select='r/i'/></out></xsl:template>\
<xsl:template match='i'><j><xsl:value-of select='@n'/></j><xsl:if test='@flag'><xsl:result-document href='s{@n}.xml'><s n='{@n}'/></xsl:result-document></xsl:if></xsl:template>";

/// SHEET over DOC as a stream, observed: the log, the total bytes of the
/// source.
fn observe(output: &str, doc: &str, text: bool, progress: Option<u64>) -> (Vec<String>, u64) {
    let s = compile_text(&sheet(output, BODY), "file:///s.xsl", &Nothing).expect("compiles");
    let files = One(doc.to_string());
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&files);
    d.xsl.scope_bytes.0.set(1);
    let read = Rc::new(Cell::new(0));
    let inv = Invocation { stream: Some(Stream { input: Box::new(Watched(std::io::Cursor::new(doc.as_bytes().to_vec()), Rc::clone(&read))), uri: "file:///d.xml".into() }), ..Invocation::default() };
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let to = Rc::clone(&log);
    let obs = Observer {
        text: text.then(|| {
            (false, Box::new(move |t: &str| -> xdm::XdmResult<()> {
                to.borrow_mut().push(format!("P {t}"));
                Ok(())
            }) as Box<dyn FnMut(&str) -> xdm::XdmResult<()>>)
        }),
        events: Some(Box::new(Logged(Rc::clone(&log), Rc::clone(&read)))),
        progress_every: progress,
    };
    run_observed(&s, &d, inv, obs).expect("runs");
    let l = log.borrow().clone();
    (l, doc.len() as u64)
}

fn read_at(e: &str) -> u64 {
    e.rsplit('@').next().unwrap().parse().unwrap()
}

#[test]
fn events_come_while_the_source_is_read() {
    let doc = records(3000);
    for text in [false, true] {
        let (log, size) = observe("", &doc, text, None);
        let elements: Vec<&String> = log.iter().filter(|l| l.starts_with("E ")).collect();
        assert_eq!(elements.len(), 1 + 3000, "out and every j");
        let first_j = elements.iter().find(|e| e.starts_with("E j")).unwrap();
        assert!(read_at(first_j) < size / 2, "text {text}: the first record's event after {} of {size} bytes", read_at(first_j));
        if text {
            // the text in parts, interleaved with the events
            let first_p = log.iter().position(|l| l.starts_with("P ")).unwrap();
            let last_e = log.iter().rposition(|l| l.starts_with("E ")).unwrap();
            assert!(first_p < last_e, "text given before the last event");
        }
    }
}

#[test]
fn indent_holds_the_events_with_the_text_and_events_alone_hold_nothing() {
    let doc = records(3000);
    let (log, size) = observe("indent='yes'", &doc, true, None);
    let parts: Vec<usize> = log.iter().enumerate().filter(|(_, l)| l.starts_with("P ")).map(|(i, _)| i).collect();
    assert_eq!(parts.len(), 1, "an indented result is one part");
    assert!(log.iter().filter(|l| l.starts_with("E ")).all(|e| read_at(e) == size), "held to the end: every event after the whole source");
    // no text asked for: nothing is held for a serialization
    let (log, size) = observe("indent='yes'", &doc, false, None);
    let first_j = log.iter().find(|e| e.starts_with("E j")).unwrap();
    assert!(read_at(first_j) < size / 2);
}

#[test]
fn a_completion_comes_when_its_result_is_closed_and_never_before_its_last_part() {
    let doc = records(3000);
    let (log, _) = observe("", &doc, true, None);
    let completes: Vec<(usize, &String)> = log.iter().enumerate().filter(|(_, l)| l.starts_with("C ")).collect();
    assert_eq!(completes.len(), 7, "six secondary results and the principal: {completes:?}");
    // each secondary's completion before the principal text of the records after its own
    for (i, c) in &completes[..6] {
        let n: usize = c.split(' ').nth(1).unwrap().trim_start_matches('s').trim_end_matches(".xml").parse().unwrap();
        assert!(c.ends_with(" 5 None xml"), "{c}: a tree of five events (document, s, its attribute, end, end)");
        if n + 200 > 3000 {
            continue;
        }
        let later = log.iter().position(|l| l.starts_with("P ") && l.contains(&format!("<j>{}</j>", n + 200))).unwrap();
        assert!(*i < later, "{c}: told at {i}, after the text of record {} at {later}", n + 200);
    }
    // the principal's last: after its last part, its bytes all of them
    let (i, c) = completes[6];
    assert_eq!(i, log.len() - 1, "the principal's completion is the last thing told");
    let given: usize = log.iter().filter_map(|l| l.strip_prefix("P ")).map(|t| t.len()).sum();
    assert!(c.starts_with("C  ") && c.contains(&format!("Some({given})")), "{c}: {given} bytes given");
}

#[test]
fn progress_only_when_asked_monotone_and_ending_at_the_source_size() {
    let doc = records(3000);
    let (log, _) = observe("", &doc, true, None);
    assert!(log.iter().all(|l| !l.starts_with("G ")), "off: none");
    let (log, size) = observe("", &doc, true, Some(4096));
    let g: Vec<Vec<u64>> = log.iter().filter_map(|l| l.strip_prefix("G ")).map(|l| l.split(' ').map(|x| x.parse().unwrap()).collect()).collect();
    assert!(g.len() >= (size / 4096) as usize / 2, "{} progress events over {size} bytes", g.len());
    for w in g.windows(2) {
        assert!(w[0].iter().zip(&w[1]).all(|(a, b)| a <= b), "monotone: {:?} then {:?}", w[0], w[1]);
    }
    assert_eq!(g.last().unwrap()[0], size, "the last counts the whole source");
    let pos = log.iter().rposition(|l| l.starts_with("G ")).unwrap();
    assert!(log[pos + 1..].iter().all(|l| l.starts_with("C ")), "the last progress comes after the last part, before the principal's completion");
}

#[test]
fn the_host_is_told_of_each_secondary_result_on_a_tree_run() {
    let s = compile_text(&sheet("", BODY), "file:///s.xsl", &Nothing).expect("compiles");
    let arena = TreeArena::new();
    let d = {
        let mut d = Dyn::empty();
        d.arena = Some(&arena);
        d
    };
    let told: Rc<RefCell<Vec<(String, u64, u64)>>> = Rc::new(RefCell::new(Vec::new()));
    let to = Rc::clone(&told);
    *d.xsl.completed.borrow_mut() = Some(Rc::new(RefCell::new(move |c: &Complete, t: &Rc<Document>| {
        to.borrow_mut().push((c.href.clone(), c.events, xdm::events::count(t)));
    })));
    let t = arena.alloc(Document::parse(&records(1000)).unwrap());
    let out = run(&s, &d, Invocation { source: Some(Item::Node(strip(&s, t, &d).root_ref())), ..Invocation::default() }).unwrap();
    let got = told.borrow().clone();
    assert_eq!(got.iter().map(|(h, ..)| h.as_str()).collect::<Vec<_>>(), ["s500.xml", "s1000.xml"]);
    assert!(got.iter().all(|(_, e, n)| e == n && *e == 5));
    assert_eq!(out.secondary.len(), 2, "and the trees in the Outcome as before");
}

#[test]
fn a_raw_results_items_are_events_and_item_boundaries() {
    let s = compile_text("<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform'><xsl:template name='xsl:initial-template'><xsl:sequence select='1, \"two\"'/><e/><xsl:sequence select='3'/></xsl:template></xsl:stylesheet>", "file:///s.xsl", &Nothing).unwrap();
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let obs = Observer { events: Some(Box::new(Logged(Rc::clone(&log), Rc::new(Cell::new(0))))), ..Observer::default() };
    let out = run_observed(&s, &d, Invocation { raw: true, ..Invocation::default() }, obs).unwrap();
    assert_eq!(out.raw.len(), 4);
    assert_eq!(*log.borrow(), ["I 1", "I two", "E e @0", "I 3"]);
}
