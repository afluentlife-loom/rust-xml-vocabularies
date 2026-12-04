//! A result as STRUCTURED EVENTS while it is being made (cl plan-0730,
//! decision 1253): the vocabulary of the CL engine's sink protocol — the
//! start and end of the document, an element's start (its name and the
//! namespace bindings it introduces), an attribute, text, a comment, a
//! processing instruction, an element's end, and a non-node item of a raw
//! result — handed to an [`EventSink`] from the same drain of the result's
//! [`crate::builder::Builder`] that the serializer's
//! [`crate::serialize::Writer`] takes ([`Tee`]): serialization is one
//! consumer of it, the events another.
//!
//! The events come in document order and are never retracted: what a
//! construct may still withdraw (an `xsl:try`'s body, `xsl:where-populated`,
//! `xsl:on-empty`) is built apart and reaches the drain only once decided.
//! What the drain holds back, and so what arrives late: an element's start
//! until its content begins or it ends (an attribute may still come); the
//! innermost element's last text (text made next is merged into it).
//! Adjacent text events may split one text node's text: their concatenation
//! is the text.

use crate::tree::{NodeKind, NodeRef, QName};
use std::rc::Rc;

/// What a result's consumer is told, event by event. Every method has a
/// default that ignores the event.
pub trait EventSink {
    fn start_document(&mut self) {}
    fn end_document(&mut self) {}
    /// An element's start: its name, and the namespace bindings (prefix, URI)
    /// it introduces — those its name, its attributes' names and its own
    /// declarations need that the elements around it did not bind so (an
    /// empty prefix the default namespace, an empty URI its undeclaring).
    fn start_element(&mut self, _name: &QName, _namespaces: &[(Rc<str>, Rc<str>)]) {}
    /// One attribute of the element just started.
    fn attribute(&mut self, _name: &QName, _value: &str) {}
    fn end_element(&mut self, _name: &QName) {}
    fn text(&mut self, _text: &str) {}
    fn comment(&mut self, _text: &str) {}
    fn processing_instruction(&mut self, _target: &str, _data: &str) {}
    /// A non-node item of a raw result, its string value: the item boundary
    /// a sequence's nodes have by their own start and end.
    fn item(&mut self, _value: &str) {}
    /// A result document is finished: after its last event, and, where it is
    /// serialized as it is made, after its last byte was given.
    fn complete(&mut self, _result: &Complete) {}
    /// How far the run has got (asked for: off unless a granularity is set).
    fn progress(&mut self, _progress: &Progress) {}
}

/// A finished result document (XSLT 3.0 §25.1 Creating Secondary Results;
/// the principal result's href is empty).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Complete {
    /// The href as the instruction gave it; "" for the principal result.
    pub href: String,
    /// The xsl:output the instruction named (`format`), None the unnamed one.
    pub output: Option<String>,
    /// The output method it is serialized by.
    pub method: String,
    /// How many events it is (as [`EventSink`] has them, document start and
    /// end included).
    pub events: u64,
    /// The bytes given for it, where it was serialized as it was made; None
    /// for a tree the host serializes.
    pub bytes: Option<u64>,
}

/// How far a run has got: the bytes read of its streamed source, and the
/// principal result's events and bytes given so far. Each is monotone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub input_bytes: u64,
    pub output_events: u64,
    pub output_bytes: u64,
}

/// What [`crate::builder::Builder::drain`] writes what it has finished to: the
/// serializer's [`crate::serialize::Writer`], an [`Events`], or both
/// ([`Tee`]).
pub trait Drain {
    /// The elements whose starts have been written, still open.
    fn depth(&self) -> usize;
    /// NODE, finished, written whole.
    fn whole(&mut self, node: NodeRef<'_>);
    /// NODE's start: an element that has content and is still being made.
    fn start(&mut self, node: NodeRef<'_>);
    /// The innermost open element's end.
    fn end(&mut self);
}

/// The drain's calls as events to an [`EventSink`], counted.
pub struct Events {
    sink: Box<dyn EventSink>,
    open: Vec<QName>,
    /// The bindings in scope, innermost last, and where each open element's
    /// own begin.
    scope: Vec<(Rc<str>, Rc<str>)>,
    marks: Vec<usize>,
    begun: bool,
    ended: bool,
    /// The events given so far.
    pub count: u64,
}

impl Events {
    pub fn new(sink: Box<dyn EventSink>) -> Events {
        Events { sink, open: Vec::new(), scope: Vec::new(), marks: Vec::new(), begun: false, ended: false, count: 0 }
    }

    /// The sink itself, for an event the drain does not make.
    pub fn sink(&mut self) -> &mut dyn EventSink {
        &mut *self.sink
    }

    /// The document's start, once.
    pub fn begin(&mut self) {
        if !std::mem::replace(&mut self.begun, true) {
            self.count += 1;
            self.sink.start_document();
        }
    }

    /// The document's end, once (its start first if nothing was made).
    pub fn finish(&mut self) {
        self.begin();
        if !std::mem::replace(&mut self.ended, true) {
            self.count += 1;
            self.sink.end_document();
        }
    }

    /// Another document follows (a raw result's next document node).
    pub fn next_document(&mut self) {
        (self.begun, self.ended) = (false, false);
    }

    /// A non-node item of a raw result.
    pub fn item(&mut self, value: &str) {
        self.count += 1;
        self.sink.item(value);
    }

    fn bound(&self, prefix: &str) -> &str {
        self.scope.iter().rev().find(|(p, _)| &**p == prefix).map_or(if prefix == "xml" { "http://www.w3.org/XML/1998/namespace" } else { "" }, |(_, u)| u)
    }

    fn element_start(&mut self, node: NodeRef<'_>) {
        let name = node.name().expect("an element is named").clone();
        self.marks.push(self.scope.len());
        let mut introduced: Vec<(Rc<str>, Rc<str>)> = Vec::new();
        let need = |p: Rc<str>, u: Rc<str>, ev: &Events, intro: &mut Vec<(Rc<str>, Rc<str>)>| {
            if &*p == "xml" || intro.iter().any(|(q, _)| *q == p) {
                return;
            }
            if ev.bound(&p) != &*u {
                intro.push((p, u));
            }
        };
        let empty: Rc<str> = Rc::from("");
        need(name.prefix.clone().unwrap_or_else(|| empty.clone()), name.namespace.clone().unwrap_or_else(|| empty.clone()), self, &mut introduced);
        for a in node.attributes() {
            if let Some(n) = a.name() {
                if let (Some(p), Some(u)) = (&n.prefix, &n.namespace) {
                    if !p.is_empty() {
                        need(p.clone(), u.clone(), self, &mut introduced);
                    }
                }
            }
        }
        for (p, u) in node.namespace_declarations() {
            need(p.clone(), u.clone(), self, &mut introduced);
        }
        introduced.sort();
        self.count += 1;
        self.sink.start_element(&name, &introduced);
        self.scope.extend(introduced);
        for a in node.attributes() {
            if let Some(n) = a.name() {
                self.count += 1;
                self.sink.attribute(n, a.value().unwrap_or(""));
            }
        }
        self.open.push(name);
    }

    fn element_end(&mut self) {
        if let Some(name) = self.open.pop() {
            let mark = self.marks.pop().unwrap_or(0);
            self.scope.truncate(mark);
            self.count += 1;
            self.sink.end_element(&name);
        }
    }
}

impl Drain for Events {
    fn depth(&self) -> usize {
        self.open.len()
    }

    fn whole(&mut self, node: NodeRef<'_>) {
        match node.kind() {
            NodeKind::Element => {
                self.element_start(node);
                for c in node.children() {
                    self.whole(c);
                }
                self.element_end();
            }
            NodeKind::Text => {
                let t = node.value().unwrap_or("");
                if !t.is_empty() {
                    self.count += 1;
                    self.sink.text(t);
                }
            }
            NodeKind::Comment => {
                self.count += 1;
                self.sink.comment(node.value().unwrap_or(""));
            }
            NodeKind::ProcessingInstruction => {
                self.count += 1;
                self.sink.processing_instruction(&node.name().expect("named").local, node.value().unwrap_or(""));
            }
            NodeKind::Document => {
                for c in node.children() {
                    self.whole(c);
                }
            }
            _ => {}
        }
    }

    fn start(&mut self, node: NodeRef<'_>) {
        self.element_start(node);
    }

    fn end(&mut self) {
        self.element_end();
    }
}

/// Two consumers of one drain: the serializer, and the events.
pub struct Tee<'a, A: Drain + ?Sized, B: Drain + ?Sized>(pub &'a mut A, pub &'a mut B);

impl<A: Drain + ?Sized, B: Drain + ?Sized> Drain for Tee<'_, A, B> {
    fn depth(&self) -> usize {
        self.0.depth()
    }
    fn whole(&mut self, node: NodeRef<'_>) {
        self.0.whole(node);
        self.1.whole(node);
    }
    fn start(&mut self, node: NodeRef<'_>) {
        self.0.start(node);
        self.1.start(node);
    }
    fn end(&mut self) {
        self.0.end();
        self.1.end();
    }
}

/// The events a finished tree is, counted (the document's start and end
/// included): [`Complete::events`] for a tree.
pub fn count(doc: &crate::tree::Document) -> u64 {
    struct Nothing;
    impl EventSink for Nothing {}
    let mut e = Events::new(Box::new(Nothing));
    e.begin();
    e.whole(doc.root_ref());
    e.finish();
    e.count
}
