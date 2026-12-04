//! The event differential (cl plan-0730, decision 1253): the port's
//! structured result events over corpus/events — each stylesheet run over
//! source.xml read as a STREAM — equal the CL engine's, recorded by
//! tools/event-differential.lisp in corpus/events/cl-events.txt (CL the
//! oracle): the principal result's events, each result document's
//! completion in the order it came, and each secondary result's events.
//! The serialized text is not what is compared; the structure is.

use std::cell::RefCell;
use std::io::Read;
use std::rc::Rc;
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::transform::{run_in_parts, run_observed, streams_source, Invocation, Observer, Stream};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::events::{Complete, Drain, EventSink, Events};
use xdm::tree::QName;

struct Nothing;

impl Resources for Nothing {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

struct Source(Vec<u8>);

impl DocSource for Source {
    fn path_of(&self, uri: &str) -> Option<String> {
        Some(uri.to_string())
    }
    fn bytes(&self, _path: &str) -> Option<&[u8]> {
        Some(&self.0)
    }
    fn open(&self, _path: &str) -> Option<Box<dyn Read>> {
        Some(Box::new(std::io::Cursor::new(self.0.clone())))
    }
}

/// The oracle's line for a string.
fn quoted(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn expanded(n: &QName) -> String {
    format!("{{{}}}{}", n.namespace.as_deref().unwrap_or(""), n.local)
}

/// Events as the oracle's lines: adjacent texts merged, completions apart.
#[derive(Default)]
pub struct Lines {
    pub lines: Vec<String>,
    pub completed: Vec<String>,
    text: Option<String>,
}

impl Lines {
    fn flush(&mut self) {
        if let Some(t) = self.text.take() {
            self.lines.push(format!("T {}", quoted(&t)));
        }
    }
    fn push(&mut self, l: String) {
        self.flush();
        self.lines.push(l);
    }
}

/// An [`EventSink`] writing [`Lines`] it shares.
pub struct Recorder(pub Rc<RefCell<Lines>>);

impl EventSink for Recorder {
    fn start_document(&mut self) {
        self.0.borrow_mut().push("SD".into());
    }
    fn end_document(&mut self) {
        self.0.borrow_mut().push("ED".into());
    }
    fn start_element(&mut self, name: &QName, namespaces: &[(Rc<str>, Rc<str>)]) {
        let b: Vec<String> = namespaces.iter().map(|(p, u)| format!("{p}={u}")).collect();
        self.0.borrow_mut().push(format!("SE {} {} [{}]", expanded(name), name.prefix.as_deref().unwrap_or(""), b.join(" ")));
    }
    fn attribute(&mut self, name: &QName, value: &str) {
        self.0.borrow_mut().push(format!("A {} {} {}", expanded(name), name.prefix.as_deref().unwrap_or(""), quoted(value)));
    }
    fn end_element(&mut self, name: &QName) {
        self.0.borrow_mut().push(format!("EE {}", expanded(name)));
    }
    fn text(&mut self, text: &str) {
        let mut l = self.0.borrow_mut();
        let t = l.text.get_or_insert_with(String::new);
        t.push_str(text);
    }
    fn comment(&mut self, text: &str) {
        self.0.borrow_mut().push(format!("C {}", quoted(text)));
    }
    fn processing_instruction(&mut self, target: &str, data: &str) {
        self.0.borrow_mut().push(format!("PI {target} {}", quoted(data)));
    }
    fn complete(&mut self, c: &Complete) {
        let mut l = self.0.borrow_mut();
        let line = if c.href.is_empty() { format!("COMPLETE \"\" {}", c.method) } else { format!("COMPLETE {} {} {}", c.href, c.method, c.events) };
        l.completed.push(line);
    }
}

/// The oracle's cases: name → lines.
fn oracle() -> Vec<(String, Vec<String>)> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/events/cl-events.txt")).expect("the oracle");
    let mut cases: Vec<(String, Vec<String>)> = Vec::new();
    for l in text.lines().filter(|l| !l.starts_with('#')) {
        match l.strip_prefix("== ") {
            Some(n) => cases.push((n.to_string(), Vec::new())),
            None => cases.last_mut().expect("a case").1.push(l.to_string()),
        }
    }
    cases
}

/// NAME's stylesheet over source.xml as a stream: its lines as the oracle
/// writes them, and, where TEXT, the principal result's text too.
fn port(name: &str, text: bool) -> (Vec<String>, Option<String>) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/events/");
    let xsl = std::fs::read_to_string(format!("{dir}{name}.xsl")).unwrap();
    let files = Source(std::fs::read(format!("{dir}source.xml")).unwrap());
    let sheet = match compile_text(&xsl, &format!("file://{dir}{name}.xsl"), &Nothing) {
        Ok(s) => s,
        Err(e) => return (vec![format!("!! {}", e.code)], None),
    };
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&files);
    d.xsl.scope_bytes.0.set(1);
    if let Err(why) = streams_source(&sheet, &d, None) {
        return (vec![format!("!! not streamed: {why}")], None);
    }
    let inv = Invocation { stream: Some(Stream { input: files.open("").unwrap(), uri: format!("file://{dir}source.xml") }), ..Invocation::default() };
    let lines = Rc::new(RefCell::new(Lines::default()));
    let given = Rc::new(RefCell::new(String::new()));
    let to = Rc::clone(&given);
    let obs = Observer {
        text: text.then(|| (true, Box::new(move |t: &str| -> xdm::XdmResult<()> {
            to.borrow_mut().push_str(t);
            Ok(())
        }) as Box<dyn FnMut(&str) -> xdm::XdmResult<()>>)),
        events: Some(Box::new(Recorder(Rc::clone(&lines)))),
        progress_every: None,
    };
    let out = match run_observed(&sheet, &d, inv, obs) {
        Ok(o) => o,
        Err(e) => return (vec![format!("!! {}", e.code)], None),
    };
    let mut l = std::mem::take(&mut *lines.borrow_mut());
    l.flush();
    let mut all = l.lines;
    all.push("-- complete".into());
    all.extend(l.completed);
    let mut secondary: Vec<_> = out.secondary.iter().collect();
    secondary.sort_by(|a, b| a.0.cmp(&b.0));
    for (href, tree, _) in secondary {
        all.push(format!("-- secondary {href}"));
        let s = Rc::new(RefCell::new(Lines::default()));
        let mut e = Events::new(Box::new(Recorder(Rc::clone(&s))));
        e.begin();
        e.whole(tree.root_ref());
        e.finish();
        let mut s = std::mem::take(&mut *s.borrow_mut());
        s.flush();
        all.extend(s.lines);
    }
    (all, text.then(|| given.borrow().clone()))
}

/// The text run_in_parts gives alone, for NAME.
fn text_alone(name: &str) -> String {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/events/");
    let xsl = std::fs::read_to_string(format!("{dir}{name}.xsl")).unwrap();
    let files = Source(std::fs::read(format!("{dir}source.xml")).unwrap());
    let sheet = compile_text(&xsl, &format!("file://{dir}{name}.xsl"), &Nothing).unwrap();
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&files);
    d.xsl.scope_bytes.0.set(1);
    let inv = Invocation { stream: Some(Stream { input: files.open("").unwrap(), uri: format!("file://{dir}source.xml") }), ..Invocation::default() };
    let given = Rc::new(RefCell::new(String::new()));
    let to = Rc::clone(&given);
    run_in_parts(&sheet, &d, inv, true, move |t| {
        to.borrow_mut().push_str(t);
        Ok(())
    })
    .unwrap();
    let t = given.borrow().clone();
    t
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "corpus/events read from disk: a page has no file system to read it from (cl plan-0730; tools/green.sh js)")]
fn the_ports_events_are_the_cl_engines() {
    let cases = oracle();
    assert!(cases.len() >= 12, "{} cases", cases.len());
    let mut differ = Vec::new();
    for (name, want) in &cases {
        let (got, _) = port(name, false);
        if &got != want {
            let at = got.iter().zip(want).position(|(a, b)| a != b).unwrap_or(got.len().min(want.len()));
            differ.push(format!("{name}: line {at}: port {:?}, CL {:?}", got.get(at), want.get(at)));
        }
    }
    assert!(differ.is_empty(), "{} of {} differ:\n{}", differ.len(), cases.len(), differ.join("\n"));
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "corpus/events read from disk: a page has no file system to read it from (cl plan-0730; tools/green.sh js)")]
fn with_text_the_events_are_the_same_and_the_text_unchanged() {
    for (name, want) in oracle() {
        if want.first().is_some_and(|l| l.starts_with("!!")) {
            continue;
        }
        let (got, text) = port(&name, true);
        assert_eq!(got, want, "{name}: the events beside the text");
        assert_eq!(text.unwrap(), text_alone(&name), "{name}: the text beside the events");
    }
}
