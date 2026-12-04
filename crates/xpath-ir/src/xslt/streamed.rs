//! Streamed evaluation (cl plan-0699, decision 1199): a guaranteed-streamable
//! construct run over a document's events (xdm::reader), what it consumes
//! made into trees a part at a time and let go.
//!
//! THE NODES. The open element, when its content has not been read, is a
//! SKELETON: a tree of its ancestors' starts and its own, which is all a
//! motionless expression may look at (XSLT 3.0 §19.6). A node that is
//! consumed is made whole, under its ancestors' starts as fn:snapshot makes
//! one, and evaluated by the evaluator every other tree is.
//!
//! THE PARTS. Where a construct selects nodes downward ([`Path`]: child steps,
//! and a last descendant one) and does something with each, the nodes are
//! taken one by one: xsl:for-each, xsl:iterate and xsl:apply-templates run
//! their bodies over each as it opens, so a body streams in its turn;
//! fn:count, fn:sum and their like fold ([`Fold`]); a call that atomizes its
//! argument is given the atomized values. Anything else HOLDS its context
//! node: the whole of it is made and the ordinary evaluator runs, so an
//! answer never depends on what this module has rules for — only the memory
//! does ([`Streamed`] counts both).
//!
//! THE SCOPES. Trees live in an arena until it is dropped, so a run over many
//! nodes is cut into scopes, each with an arena and a dynamic context of its
//! own ([`Dyn::scope`]) that sees the outer one's values; what leaves a scope
//! is moved to the outer arena ([`leave`]). No lifetime is extended: a value
//! of the outer scope is one of the inner, and not the reverse.

use super::exec::{self, push_items, R};
use super::ir::*;
use super::{RuleCtx, ITERATE_BREAK, ITERATE_NEXT};
use crate::ctx::{coerce, Cx, Dyn, Frame};
use crate::funcs::{atomize, F};
use crate::plan::{Expr, NodeTest, Part};
use crate::types::KindT;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::rc::Rc;
use xdm::arena::TreeArena;
use xdm::builder::Builder;
use xdm::reader::{Attribute, Events, Feed, Start};
use xdm::rt::{self, Axis, Focus, Item, OnNoMatch, Seq};
use xdm::tree::{QName, TreeEvents};
use xdm::{AtomicValue, Document, NodeKind, NodeRef, XdmError, XdmResult};

/// What streaming did in one evaluation.
#[derive(Debug, Default, Clone)]
pub struct Streamed {
    /// The documents read as streams.
    pub documents: usize,
    /// The nodes held whole because what consumes them has no rule here:
    /// (what, how deep — 0 the document node, 1 the document element).
    pub held: Vec<(&'static str, usize)>,
}

/// The bytes, about, a scope's trees take before they are let go.
const SCOPE: u64 = 1 << 18;

/// The setting State::scope_bytes has unless a host gives another.
pub struct ScopeBytes(pub std::cell::Cell<u64>);

impl Default for ScopeBytes {
    fn default() -> Self {
        ScopeBytes(std::cell::Cell::new(SCOPE))
    }
}

/// How deep an element may be open and still be streamed into. Each open
/// element's skeleton is its ancestors' starts again, so a document nested N
/// deep would be N squared over two of them; one open deeper is made whole.
const DEEPEST: usize = 256;

/// The position's size, which nothing streamable reads (XSLT 3.0
/// §19.8.9.14).
const UNKNOWN: usize = i64::MAX as usize;

/// The global variable a consumed operand's value is bound to while the rest
/// of its expression is evaluated; no stylesheet can name it.
const HOLE: &str = "\u{0}operand";

/// The shapes found so far, by the expression's address, whether its context
/// node is a document node, and whether its value is atomized; and the
/// instructions that consume in each constructor, by its address and length.
/// The addresses are the running stylesheet's, which the evaluation holds.
pub(crate) type Shapes = Rc<RefCell<HashMap<(usize, bool, bool), Rc<Shape>>>>;
pub(crate) type Moving = Rc<RefCell<HashMap<(usize, usize), usize>>>;

// ---------------------------------------------------------------------
// the events

struct Tag {
    name: QName,
    namespaces: Vec<(Rc<str>, Rc<str>)>,
    attributes: Vec<(QName, Rc<str>, Option<xdm::tree::AttrType>)>,
    entity_base: Option<Rc<str>>,
    /// Its place in document order, its attributes after it.
    place: u64,
}

#[derive(Clone)]
enum Event {
    Start(Rc<Tag>),
    End,
    /// Each with its place.
    Text(Rc<str>, u64),
    Comment(Rc<str>, u64),
    Pi(Rc<str>, Rc<str>, u64),
}

/// The events read and not yet taken, the stylesheet's whitespace stripping
/// done (XSLT 3.0 §4.3).
#[derive(Default)]
struct Queue {
    events: VecDeque<Event>,
    rules: Vec<rt::StripRule>,
    /// Of each open element: its whitespace is preserved, or stripped.
    scope: Vec<(bool, bool)>,
    /// The nodes so far, but the document node.
    nodes: u64,
    unparsed: Option<Rc<[xdm::dtd::UnparsedEntity]>>,
}

impl Queue {
    /// The place of a node of N, itself and its attributes.
    fn next(&mut self, n: usize) -> u64 {
        let at = self.nodes + 1;
        self.nodes += n as u64;
        at
    }
}

impl Events for Queue {
    fn unparsed(&mut self, entities: &Rc<[xdm::dtd::UnparsedEntity]>) {
        self.unparsed = Some(Rc::clone(entities));
    }

    fn start(&mut self, s: Start<'_>) -> XdmResult<()> {
        if !self.rules.is_empty() {
            let space = s.attributes.iter().find(|a| a.name.namespace.as_deref() == Some(crate::plan::XML_NS) && &*a.name.local == "space");
            let preserve = space.map_or(self.scope.last().is_some_and(|s| s.0), |a| &*a.value == "preserve");
            self.scope.push((preserve, !preserve && rt::strips(&self.rules, Some(&s.name))));
        }
        let place = self.next(1 + s.attributes.len());
        let attributes: Vec<_> = s.attributes.drain(..).map(|Attribute { name, value, ty }| (name, value, ty)).collect();
        self.events.push_back(Event::Start(Rc::new(Tag { name: s.name, namespaces: std::mem::take(s.namespaces), attributes, entity_base: s.entity_base, place })));
        Ok(())
    }
    fn end(&mut self) -> XdmResult<()> {
        self.scope.pop();
        self.events.push_back(Event::End);
        Ok(())
    }
    fn text(&mut self, t: &str) -> XdmResult<()> {
        if !(self.scope.last().is_some_and(|s| s.1) && t.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))) {
            let at = self.next(1);
            self.events.push_back(Event::Text(Rc::from(t), at));
        }
        Ok(())
    }
    fn comment(&mut self, t: &str, _: Option<Rc<str>>) -> XdmResult<()> {
        let at = self.next(1);
        self.events.push_back(Event::Comment(Rc::from(t), at));
        Ok(())
    }
    fn pi(&mut self, target: &str, data: &str, _: Option<Rc<str>>) -> XdmResult<()> {
        let at = self.next(1);
        self.events.push_back(Event::Pi(Rc::from(target), Rc::from(data), at));
        Ok(())
    }
}

/// A document being read: its events one by one, and the open elements.
pub struct Cursor<'h> {
    input: Box<dyn Read>,
    docs: Option<&'h dyn crate::ctx::DocSource>,
    /// None at the input's end.
    feed: Option<Feed<Queue>>,
    rest: Queue,
    buf: Vec<u8>,
    /// The bytes, about, the nodes taken so far are as trees.
    taken: u64,
    open: Vec<Rc<Tag>>,
    base: String,
    /// The document's order among documents.
    order: u64,
    /// The document elements and the texts beside them so far.
    top: (usize, usize),
    ended: bool,
}

/// A node of the stream: an element just opened, or another child, whole.
enum Found {
    /// The depth it is open at.
    Element(usize),
    Leaf(Event),
}

impl<'h> Cursor<'h> {
    pub fn new(input: Box<dyn Read>, base: &str, sheet: &Stylesheet, docs: Option<&'h dyn crate::ctx::DocSource>) -> Cursor<'h> {
        let queue = Queue { rules: if sheet.strip.iter().any(|r| r.strip) { sheet.strip.clone() } else { Vec::new() }, ..Queue::default() };
        Cursor { input, docs, feed: Some(Feed::new(queue, Some(base))), rest: Queue::default(), buf: vec![0; 1 << 16], taken: 0, open: Vec::new(), base: base.to_string(), order: Document::empty().order(), top: (0, 0), ended: false }
    }

    fn unreadable(&self, e: impl std::fmt::Display) -> XdmError {
        XdmError::new("FODC0002", format!("{}: {e}", self.base))
    }

    /// The next event; None at the document's end.
    fn next(&mut self) -> XdmResult<Option<Event>> {
        loop {
            let queue = self.feed.as_mut().map_or(&mut self.rest, |f| f.events_mut());
            if let Some(e) = queue.events.pop_front() {
                const NODE: u64 = 200;
                self.taken += match &e {
                    Event::Start(t) => NODE * (1 + t.attributes.len() as u64),
                    Event::Text(t, _) | Event::Comment(t, _) | Event::Pi(_, t, _) => NODE + t.len() as u64,
                    Event::End => 0,
                };
                match &e {
                    Event::Start(t) => {
                        self.top.0 += self.open.is_empty() as usize;
                        self.open.push(Rc::clone(t));
                    }
                    Event::End => {
                        self.open.pop();
                    }
                    Event::Text(..) => self.top.1 += self.open.is_empty() as usize,
                    _ => {}
                }
                return Ok(Some(e));
            }
            if self.feed.is_none() {
                // a document has one element and no text beside it
                // (Dyn::document_at's rule)
                if !std::mem::replace(&mut self.ended, true) && self.top != (1, 0) {
                    return Err(self.unreadable("not a well-formed document"));
                }
                return Ok(None);
            }
            self.more()?;
        }
    }

    /// The input's next bytes read.
    fn more(&mut self) -> R {
        let Some(mut feed) = self.feed.take() else { return Ok(()) };
        let n = loop {
            match self.input.read(&mut self.buf) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                r => break r.map_err(|e| self.unreadable(e))?,
            }
        };
        let wrap = |e: XdmError| crate::ctx::unless_quota(e, |e| XdmError::new("FODC0002", format!("{}: {e}", self.base)));
        // the DTD's external entities are the document source's
        let docs = self.docs;
        let buf = &self.buf[..n];
        let read = || if n == 0 { feed.finish().map(Ok) } else { feed.push(buf).map(|()| Err(feed)) };
        let read = match docs {
            Some(docs) => xdm::dtd::with_loader(&|u| docs.entity(u), read),
            None => read(),
        };
        match read.map_err(wrap)? {
            Ok(rest) => self.rest = rest,
            Err(feed) => self.feed = Some(feed),
        }
        Ok(())
    }

    /// The document node, what is declared before its first child known.
    fn document<'s>(&mut self, arena: &'s TreeArena) -> XdmResult<NodeRef<'s>> {
        while self.feed.as_ref().is_some_and(|f| f.events().events.is_empty()) {
            self.more()?;
        }
        self.skeleton(0, arena)
    }

    /// Everything to the end of the element open at LEVEL (0: the document).
    fn finish(&mut self, level: usize) -> XdmResult<()> {
        while self.open.len() >= level && (level > 0 || !self.ended) {
            if self.next()?.is_none() {
                break;
            }
        }
        Ok(())
    }

    fn consumed(&self, level: usize) -> bool {
        if level == 0 { self.ended } else { self.open.len() < level }
    }

    /// The trees' maker, the first N open elements' starts given to it.
    fn begin(&self, n: usize) -> XdmResult<TreeEvents> {
        let mut t = TreeEvents::new();
        if let Some(u) = &self.feed.as_ref().map_or(&self.rest, Feed::events).unparsed {
            t.unparsed(u);
        }
        for tag in &self.open[..n] {
            t.place(self.order, tag.place);
            start(&mut t, tag)?;
        }
        Ok(t)
    }

    fn lend<'s>(&self, t: TreeEvents, index: usize, arena: &'s TreeArena) -> NodeRef<'s> {
        let mut doc = t.document(Some(&self.base));
        if let Some(d) = Rc::get_mut(&mut doc) {
            d.document_uri = Some(self.base.clone());
        }
        arena.alloc(doc).node_ref(index)
    }

    /// The element open at LEVEL (0: the document node), its content not in
    /// it.
    fn skeleton<'s>(&self, level: usize, arena: &'s TreeArena) -> XdmResult<NodeRef<'s>> {
        let mut t = self.begin(level.saturating_sub(1))?;
        let at = if level == 0 { 0 } else { t.next_index() };
        t.place(self.order, if level > 0 { self.open[level - 1].place } else { 1 });
        if level > 0 {
            start(&mut t, &self.open[level - 1])?;
        }
        Ok(self.lend(t, at, arena))
    }

    /// The same with its content, which is read.
    fn whole<'s>(&mut self, level: usize, arena: &'s TreeArena) -> XdmResult<NodeRef<'s>> {
        let mut t = self.begin(level.saturating_sub(1))?;
        let at = if level == 0 { 0 } else { t.next_index() };
        t.place(self.order, if level > 0 { self.open[level - 1].place } else { 1 });
        if level > 0 {
            start(&mut t, &self.open[level - 1])?;
        }
        while let Some(e) = self.next()? {
            give(&mut t, &e)?;
            if level > 0 && self.open.len() < level {
                break;
            }
        }
        Ok(self.lend(t, at, arena))
    }

    /// A child of the open element that is not an element.
    fn leaf<'s>(&self, e: &Event, arena: &'s TreeArena) -> XdmResult<NodeRef<'s>> {
        let mut t = self.begin(self.open.len())?;
        let at = t.next_index();
        if let Event::Text(_, p) | Event::Comment(_, p) | Event::Pi(_, _, p) = e {
            t.place(self.order, *p);
        }
        give(&mut t, e)?;
        Ok(self.lend(t, at, arena))
    }
}

fn start(t: &mut TreeEvents, tag: &Tag) -> XdmResult<()> {
    let mut attributes = tag.attributes.iter().map(|(n, v, ty)| Attribute { name: n.clone(), value: Rc::clone(v), ty: *ty }).collect();
    t.start(Start { name: tag.name.clone(), namespaces: &mut tag.namespaces.clone(), attributes: &mut attributes, entity_base: tag.entity_base.clone() })
}

fn give(t: &mut TreeEvents, e: &Event) -> XdmResult<()> {
    match e {
        Event::Start(tag) => start(t, tag),
        Event::End => t.end(),
        Event::Text(s, _) => t.text(s),
        Event::Comment(s, _) => t.comment(s, None),
        Event::Pi(target, data, _) => t.pi(target, data, None),
    }
}

// ---------------------------------------------------------------------
// what an expression reads of its context node

/// Functions that ask of a node what its start tag answers.
fn inspects(f: &F) -> bool {
    matches!(f, F::Name | F::LocalName | F::NodeName | F::NamespaceUri | F::GenerateId | F::Exists | F::Empty | F::Count | F::BaseUri | F::DocumentUri | F::InScopePrefixes | F::NamespaceUriForPrefix | F::ResolveQName)
}

/// Is E the context node itself, or one of those around it, which its
/// consumer may look into?
fn bare(e: &Expr) -> bool {
    match e {
        Expr::ContextItem => true,
        Expr::Step { axis: Axis::SelfAxis | Axis::AncestorOrSelf, .. } => true,
        Expr::Path(v) => v.last().is_some_and(bare),
        Expr::Filter(a, _) | Expr::Treat(a, _) => bare(a),
        Expr::Ext(x) => match x.part() {
            Some(Part::Base(_, e) | Part::Collation(_, e)) => bare(e),
            Some(Part::Call("current", _)) => true,
            _ => false,
        },
        _ => false,
    }
}

/// E reads no node's children, whatever node it is evaluated in.
fn no_down(e: &Expr) -> bool {
    match e {
        Expr::Step { axis, preds, .. } => matches!(axis, Axis::Attribute | Axis::Namespace | Axis::SelfAxis | Axis::Parent | Axis::Ancestor | Axis::AncestorOrSelf) && preds.iter().all(no_down),
        Expr::Root | Expr::DynStep { .. } | Expr::ItemStep | Expr::DynCall(..) | Expr::InlineFn(_) | Expr::Partial(..) => false,
        Expr::Xq(x) => matches!(&**x, crate::xqeval::Xq::UserCall(_, args) if args.iter().all(no_down)),
        Expr::Ext(x) => match x.part() {
            Some(Part::Base(_, e) | Part::Collation(_, e)) => no_down(e),
            Some(Part::Call(f, args)) => !matches!(f, "key" | "document" | "accumulator-before" | "accumulator-after" | "current-group" | "current") && args.iter().all(no_down),
            None => false,
        },
        Expr::Call(b, args) => !matches!(b.body, F::Root | F::Last | F::HasChildren | F::Path) && args.iter().all(no_down),
        other => other.parts().iter().all(|c| no_down(c)),
    }
}

/// Is E the same evaluated on its context node's start tag as on the node —
/// a motionless expression, of the shapes this looks for?
fn still(e: &Expr) -> bool {
    if bare(e) {
        return false;
    }
    match e {
        Expr::Root | Expr::DynStep { .. } | Expr::ItemStep => false,
        Expr::Step { axis, preds, .. } => matches!(axis, Axis::Attribute | Axis::Namespace | Axis::Parent | Axis::Ancestor) && preds.iter().all(no_down),
        // an attribute's value is all there, an element's is not: a path that
        // has reached an attribute may read it
        Expr::Path(v) => {
            let mut on_attribute = false;
            for (i, s) in v.iter().enumerate() {
                let fine = match s {
                    Expr::ContextItem => true,
                    Expr::Step { axis, preds, .. } => {
                        let up = matches!(axis, Axis::SelfAxis | Axis::AncestorOrSelf | Axis::Parent | Axis::Ancestor | Axis::Attribute | Axis::Namespace);
                        on_attribute = *axis == Axis::Attribute;
                        up && preds.iter().all(no_down)
                    }
                    other if i == 0 && bare(other) => true,
                    other if on_attribute => no_down(other),
                    other => still(other),
                };
                if !fine {
                    return false;
                }
            }
            true
        }
        Expr::SimpleMap(a, b) => if bare(a) { still(b) } else { still(a) && no_down(b) },
        Expr::Filter(a, p) => still(a) && p.iter().all(no_down),
        Expr::Call(b, args) if inspects(&b.body) => args.iter().all(|a| bare(a) || still(a)),
        // with no argument they read the context node
        Expr::Call(b, args) => !matches!(b.body, F::Last | F::Root | F::HasChildren | F::Path) && !(args.is_empty() && b.uses_focus() && !matches!(b.body, F::Position)) && args.iter().all(still),
        Expr::InstanceOf(a, t) => still(a) || bare(a) && !matches!(&t.item, Some(crate::types::ItemT::Node(KindT::Document(Some(_))))),
        Expr::DynCall(f, args) => still(f) && args.iter().flatten().all(still),
        Expr::InlineFn(_) | Expr::Partial(..) => e.parts().iter().all(|c| still(c)),
        Expr::Xq(x) => matches!(&**x, crate::xqeval::Xq::UserCall(_, args) if args.iter().all(still)),
        Expr::Ext(x) => match x.part() {
            Some(Part::Base(_, e) | Part::Collation(_, e)) => still(e),
            Some(Part::Call(f, args)) => !matches!(f, "key" | "accumulator-before" | "accumulator-after" | "current") && !(args.is_empty() && matches!(f, "copy-of" | "snapshot")) && args.iter().all(still),
            None => false,
        },
        other => other.parts().iter().all(|c| still(c)),
    }
}

/// Nodes selected downward from the context node, in the order they come.
pub(crate) struct Path {
    steps: Vec<(NodeTest, Vec<Expr>)>,
    /// The last step is on the descendant axis.
    deep: bool,
    /// What is made of each node selected.
    rest: Vec<Rest>,
}

pub(crate) enum Rest {
    /// The later steps of the path.
    Steps(Expr),
    /// Each item mapped, `!'.
    Map(Expr),
    /// Each item bound to a variable.
    For(Expr),
    /// The results so far filtered by their place among all of them.
    Filter(Expr),
    /// Those whose place is from one number, as far below another as a third
    /// (fn:subsequence, fn:tail).
    Between(Expr, Option<Expr>),
    /// Those whose place is none of these (fn:remove).
    Without(Expr),
    /// The first.
    First,
    /// A grounded operand's items before them (the second: after), a
    /// comma's; or a set operator's nodes, in document order.
    Beside(Expr, bool),
    Union(Expr),
    Except(Expr),
    /// A grounded operand's items put before one place among them.
    Insert(Expr, Expr),
    /// They put before that place among a grounded operand's items.
    Into(Expr, Expr),
    /// As they are, if there are as many as fn:one-or-more, fn:zero-or-one or
    /// fn:exactly-one allows.
    Cardinality(F),
    /// No node that is inside another of them (fn:outermost); that is the
    /// path's to see to.
    Outermost,
}

/// E as a [`Path`] from its context node.
fn path(e: &Expr) -> Option<Path> {
    let one = |r: Rest, mut p: Path| {
        p.rest.push(r);
        Some(p)
    };
    let dot = || Box::new(Expr::ContextItem);
    match e {
        Expr::Step { .. } => steps(std::slice::from_ref(e)),
        Expr::Path(v) => steps(v),
        Expr::SimpleMap(a, b) => one(Rest::Map((**b).clone()), path(a)?),
        // last() cannot be known
        Expr::Filter(a, preds) => {
            let mut p = path(a)?;
            for x in preds {
                if reads_last(x) {
                    return None;
                }
                p.rest.push(Rest::Filter(x.clone()));
            }
            Some(p)
        }
        Expr::Treat(a, t) if matches!(t.occ, crate::types::Occ::Star) => one(Rest::Map(Expr::Treat(dot(), t.clone())), path(a)?),
        Expr::For(a, b) if still(b) => one(Rest::For((**b).clone()), path(a)?),
        // a comma, one of whose operands is streamed
        Expr::Seq(v) => {
            let moving: Vec<usize> = (0..v.len()).filter(|i| !still(&v[*i])).collect();
            let [i] = moving.as_slice() else { return None };
            let mut p = path(&v[*i])?;
            let beside = |v: &[Expr]| if let [e] = v { e.clone() } else { Expr::Seq(v.to_vec()) };
            if *i > 0 {
                p.rest.push(Rest::Beside(beside(&v[..*i]), false));
            }
            if i + 1 < v.len() {
                p.rest.push(Rest::Beside(beside(&v[i + 1..]), true));
            }
            Some(p)
        }
        // a set operator with nodes of other documents
        Expr::Union(a, b) | Expr::Except(a, b) | Expr::Intersect(a, b) if grounded(a) != grounded(b) => {
            let (moving, other, first) = if grounded(a) { (b, a, false) } else { (a, b, true) };
            let mut p = path(moving)?;
            if !of_nodes(&p) || !p.rest.iter().all(|r| matches!(r, Rest::Steps(_))) {
                return None;
            }
            match e {
                Expr::Union(..) => p.rest.push(Rest::Union((**other).clone())),
                Expr::Except(..) if first => p.rest.push(Rest::Except((**other).clone())),
                _ => return None,
            }
            Some(p)
        }
        Expr::Call(b, args) => match (b.body, args.as_slice()) {
            (F::Data, [a]) => one(Rest::Map(Expr::Call(*b, vec![Expr::ContextItem])), path(a)?),
            (F::Tail, [a]) => one(Rest::Between(Expr::Const(vec![crate::plan::Frozen::Integer(2)]), None), path(a)?),
            (F::Head, [a]) => one(Rest::First, path(a)?),
            (F::Subsequence, [a, from]) if still(from) => one(Rest::Between(from.clone(), None), path(a)?),
            (F::Subsequence, [a, from, n]) if still(from) && still(n) => one(Rest::Between(from.clone(), Some(n.clone())), path(a)?),
            (F::Remove, [a, at]) if still(at) => one(Rest::Without(at.clone()), path(a)?),
            (F::InsertBefore, [a, at, x]) if still(at) && still(x) => one(Rest::Insert(at.clone(), x.clone()), path(a)?),
            (F::InsertBefore, [x, at, a]) if still(at) && still(x) => one(Rest::Into(at.clone(), x.clone()), path(a)?),
            (f @ (F::OneOrMore | F::ZeroOrOne | F::ExactlyOne), [a]) => one(Rest::Cardinality(f), path(a)?),
            (F::Unordered, [a]) => path(a),
            (F::Outermost, [a]) => one(Rest::Outermost, path(a).filter(|p| p.rest.is_empty())?),
            _ => None,
        },
        Expr::Ext(x) => match x.part() {
            Some(Part::Call("copy-of" | "snapshot", [a])) => {
                let p = path(a)?;
                one(Rest::Map(x.on_context()?), p)
            }
            _ => None,
        },
        _ => None,
    }
}

/// A last step that gives no node, so that nothing is put in order.
fn atomic_step(e: &Expr) -> bool {
    matches!(e, Expr::Call(b, _) if matches!(b.body, F::String | F::Data | F::Name | F::LocalName | F::Number | F::StringLength | F::NormalizeSpace))
}

/// A motionless expression whose nodes, if any, are not the stream's.
fn grounded(e: &Expr) -> bool {
    still(e) && !e.uses_focus()
}

fn reads_last(e: &Expr) -> bool {
    match e {
        Expr::Call(b, args) => matches!(b.body, F::Last) || args.iter().any(reads_last),
        Expr::FnRef(b, _) => matches!(b.body, F::Last),
        Expr::Xq(_) => true,
        other => other.parts().iter().any(|c| reads_last(c)),
    }
}

fn steps(v: &[Expr]) -> Option<Path> {
    let mut p = Path { steps: Vec::new(), deep: false, rest: Vec::new() };
    let any = |t: &NodeTest| matches!(t, NodeTest::Kind(KindT::AnyNode));
    let mut i = 0;
    while let Some(s) = v.get(i) {
        match s {
            Expr::ContextItem if p.steps.is_empty() => {}
            // `/' where the context is the document node: the caller's to say
            Expr::Root if i == 0 => {}
            Expr::Step { axis: Axis::SelfAxis, test, preds } if p.steps.is_empty() && any(test) && preds.is_empty() => {}
            Expr::Step { axis: Axis::Child, test, preds } if preds.iter().all(|x| no_down(x) && !reads_last(x)) => p.steps.push((test.clone(), preds.clone())),
            Expr::Step { axis: Axis::Descendant, test, preds } if preds.iter().all(|x| no_down(x) && !x.may_be_positional()) => {
                p.steps.push((test.clone(), preds.clone()));
                p.deep = true;
            }
            Expr::Step { axis: Axis::DescendantOrSelf, test, preds } if any(test) && preds.is_empty() => match v.get(i + 1) {
                Some(Expr::Step { axis: Axis::Child, test, preds }) if preds.iter().all(|x| no_down(x) && !x.may_be_positional()) => {
                    p.steps.push((test.clone(), preds.clone()));
                    p.deep = true;
                    i += 1;
                }
                _ => break,
            },
            _ => break,
        }
        i += 1;
        if p.deep {
            break;
        }
    }
    if p.steps.is_empty() {
        // `tail(a/b)/c': steps from what another expression selects
        let (first, rest) = v.split_first()?;
        if rest.is_empty() || matches!(first, Expr::Step { .. } | Expr::Root | Expr::ContextItem) || !rest.iter().all(own) {
            return None;
        }
        let mut p = path(first)?;
        // an operand that is no node of this document is in no order with it
        if p.rest.iter().any(|r| matches!(r, Rest::Into(..) | Rest::Insert(..) | Rest::Beside(..))) && !rest.iter().all(atomic_step) {
            return None;
        }
        p.rest.push(Rest::Steps(if let [e] = rest { e.clone() } else { Expr::Path(rest.to_vec()) }));
        return Some(p);
    }
    if i < v.len() {
        p.rest.push(Rest::Steps(if i + 1 == v.len() { v[i].clone() } else { Expr::Path(v[i..].to_vec()) }));
    }
    // a path's result has each node once: what a later step reaches from
    // several of the nodes would be found once for each
    if !v[i..].iter().all(own) {
        return None;
    }
    Some(p)
}

/// Are the nodes E gives the context node, or in it, so that no other context
/// node of its path gives them too?
fn own(e: &Expr) -> bool {
    match e {
        Expr::Step { axis, .. } => matches!(axis, Axis::Child | Axis::Descendant | Axis::DescendantOrSelf | Axis::SelfAxis | Axis::Attribute | Axis::Namespace),
        Expr::Path(v) => v.iter().all(own),
        Expr::ContextItem | Expr::Empty | Expr::Const(_) => true,
        Expr::Union(a, b) | Expr::SimpleMap(a, b) | Expr::If(_, a, b) => own(a) && own(b),
        Expr::Seq(v) => v.iter().all(own),
        Expr::Intersect(a, _) | Expr::Except(a, _) | Expr::Filter(a, _) | Expr::Treat(a, _) => own(a),
        // the built-ins that give nodes give their argument's, or another
        // document's
        Expr::Call(b, args) => match b.body {
            F::Root | F::Id | F::ElementWithId | F::Idref | F::Doc | F::Collection | F::FunctionLookup | F::Apply | F::ForEach | F::ForEachPair | F::FoldLeft | F::FoldRight | F::ParseXml | F::ParseXmlFragment => false,
            F::Head | F::Tail | F::Subsequence | F::Remove | F::InsertBefore | F::Reverse | F::Filter | F::Sort | F::Innermost | F::Outermost | F::Unordered | F::Trace | F::ExactlyOne | F::ZeroOrOne | F::OneOrMore => args.iter().all(own),
            _ => true,
        },
        Expr::Ext(x) => match x.part() {
            Some(Part::Base(_, e) | Part::Collation(_, e)) => own(e),
            Some(Part::Call(f, _)) => matches!(f, "copy-of" | "snapshot"),
            None => false,
        },
        Expr::Arith(..) | Expr::Unary { .. } | Expr::General(..) | Expr::GeneralRange { .. } | Expr::Value(..) | Expr::Node(..) | Expr::And(..) | Expr::Or(..) | Expr::Concat(..) | Expr::Range(..) | Expr::Cast { .. } | Expr::Castable { .. } | Expr::InstanceOf(..) | Expr::Quant { .. } => true,
        _ => false,
    }
}

/// Does E begin at the root of its context node's tree?
fn rooted(e: &Expr) -> bool {
    match e {
        Expr::Root => true,
        Expr::Path(v) => v.first().is_some_and(rooted),
        Expr::SimpleMap(a, _) | Expr::Filter(a, _) | Expr::Treat(a, _) => rooted(a),
        Expr::Ext(x) => match x.part() {
            Some(Part::Base(_, e) | Part::Collation(_, e)) => rooted(e),
            Some(Part::Call(_, args)) => args.iter().any(rooted),
            None => false,
        },
        other => other.parts().iter().any(|c| rooted(c)),
    }
}

/// How an expression that consumes its context node is evaluated.
pub(crate) enum Shape {
    /// It does not.
    Still,
    /// The context node's string value, untyped.
    OwnText,
    Items(Path),
    /// The call, its argument [`HOLE`].
    Fold(F, Path, Expr),
    /// One operand consumes; the rest is evaluated with its value as [`HOLE`],
    /// atomized first where what takes it atomizes it.
    Operand { e: Expr, shape: Rc<Shape>, atomized: bool, rest: Expr },
    /// A conditional whose branches consume.
    If(Expr, (Expr, Rc<Shape>), (Expr, Rc<Shape>)),
    /// `instance of': each item's, and how many there are.
    InstanceOf(Path, Expr, crate::types::Occ),
    /// `some' and `every' over a path, its variable the condition's.
    Quantified { every: bool, path: Path, holds: Expr },
    /// A binding whose value consumes, or whose body does.
    Let(Expr, Rc<Shape>, Expr),
    LetIn(Expr, Expr, Rc<Shape>),
    Base(String, Expr, Rc<Shape>),
    Collation(String, Expr, Rc<Shape>),
    /// No rule: its context node is held.
    Hold,
}

/// The functions of one argument whose value over a sequence is a fold.
fn folds(f: &F) -> bool {
    matches!(f, F::Count | F::Exists | F::Empty | F::Sum | F::Avg | F::Min | F::Max)
}

/// The functions that atomize every argument.
fn atomizes(f: &F) -> bool {
    matches!(
        f,
        F::Data | F::StringJoin | F::DistinctValues | F::IndexOf | F::Concat | F::Contains | F::StartsWith | F::EndsWith | F::String | F::Number | F::NormalizeSpace | F::StringLength | F::UpperCase | F::LowerCase | F::Substring | F::SubstringBefore | F::SubstringAfter | F::Tokenize | F::Matches | F::Replace | F::Translate | F::Abs | F::Round | F::Floor | F::Ceiling | F::Sum | F::Avg | F::Min | F::Max
    )
}

/// Are the results nodes?
fn of_nodes(p: &Path) -> bool {
    p.rest.iter().all(|r| match r {
        Rest::Steps(Expr::Step { .. }) => true,
        Rest::Steps(Expr::Path(v)) => matches!(v.last(), Some(Expr::Step { .. })),
        Rest::Steps(_) | Rest::Map(_) | Rest::For(_) | Rest::Beside(..) | Rest::Insert(..) | Rest::Into(..) => false,
        _ => true,
    })
}

/// E's shape where its context node is the document node (AT_ROOT) or not;
/// ATOMIZED: what takes its value atomizes it.
fn shape(e: &Expr, at_root: bool, atomized: bool) -> Shape {
    if still(e) {
        return Shape::Still;
    }
    if !at_root && rooted(e) {
        return Shape::Hold;
    }
    if atomized && matches!(e, Expr::ContextItem) {
        return Shape::OwnText;
    }
    // a function of the context node's value, as of one argument
    if let Expr::Call(b, args) = e {
        if args.is_empty() && matches!(b.body, F::String | F::Data | F::Number | F::NormalizeSpace | F::StringLength) {
            if let Some(b) = crate::funcs::id_name(b.id).and_then(|(ns, l)| crate::funcs::Builtin::resolve(ns, l, 1, xdm_generated::function_table::function_id(ns, l, 1)?)) {
                return Shape::Operand { e: Expr::ContextItem, shape: Rc::new(Shape::OwnText), atomized: true, rest: Expr::Call(b, vec![Expr::Global(HOLE.to_string())]) };
            }
        }
    }
    if let Expr::Ext(x) = e {
        match x.part() {
            Some(Part::Base(b, inner)) => return Shape::Base(b.to_string(), inner.clone(), Rc::new(shape(inner, at_root, atomized))),
            Some(Part::Collation(c, inner)) => return Shape::Collation(c.to_string(), inner.clone(), Rc::new(shape(inner, at_root, atomized))),
            _ => {}
        }
    }
    if let Some(p) = path(e) {
        return Shape::Items(p);
    }
    if let Expr::Call(b, args) = e {
        if args.len() == 1 && folds(&b.body) {
            if let Some(p) = path(&args[0]) {
                return Shape::Fold(b.body, p, Expr::Call(*b, vec![Expr::Global(HOLE.to_string())]));
            }
        }
        // the zero value of fn:sum is for none at all
        if args.len() == 2 && matches!(b.body, F::Sum) && still(&args[1]) {
            if let Some(p) = path(&args[0]) {
                return Shape::Fold(b.body, p, Expr::Call(*b, vec![Expr::Global(HOLE.to_string()), args[1].clone()]));
            }
        }
        // a node's effective boolean value is that it is there
        if matches!(b.body, F::Boolean | F::Not) {
            if let Some(p) = path(&args[0]).filter(of_nodes) {
                return Shape::Fold(if matches!(b.body, F::Not) { F::Empty } else { F::Exists }, p, Expr::Empty);
            }
        }
    }
    if let Expr::Quant { every, input, body } = e {
        if let (true, Some(p)) = (still(body), path(input)) {
            return Shape::Quantified { every: *every, path: p, holds: (**body).clone() };
        }
    }
    if let Expr::InstanceOf(a, t) = e {
        if let Some(p) = path(a) {
            let one = crate::types::SeqType { item: t.item.clone(), occ: crate::types::Occ::One };
            return Shape::InstanceOf(p, Expr::InstanceOf(Box::new(Expr::ContextItem), one), t.occ);
        }
    }
    if let Expr::Let(v, body) = e {
        if still(v) {
            return Shape::LetIn((**v).clone(), (**body).clone(), Rc::new(shape(body, at_root, atomized)));
        }
        if still(body) {
            let s = shape(v, at_root, false);
            if matches!(s, Shape::Fold(..) | Shape::Operand { .. } | Shape::InstanceOf(..) | Shape::Quantified { .. }) || matches!(&s, Shape::Items(p) if !of_nodes(p)) {
                return Shape::Let((**v).clone(), Rc::new(s), (**body).clone());
            }
        }
        return Shape::Hold;
    }
    if let Expr::If(c, a, b) = e {
        if still(c) {
            return Shape::If((**c).clone(), ((**a).clone(), Rc::new(shape(a, at_root, atomized))), ((**b).clone(), Rc::new(shape(b, at_root, atomized))));
        }
    }
    // one operand consumes, in the focus the whole has
    let takes = match e {
        Expr::Call(b, _) => Some(atomizes(&b.body)),
        Expr::Arith(..) | Expr::Unary { .. } | Expr::General(..) | Expr::GeneralRange { .. } | Expr::Value(..) | Expr::Concat(..) | Expr::Range(..) | Expr::Cast { .. } | Expr::Castable { .. } => Some(true),
        Expr::Seq(_) => Some(atomized),
        Expr::And(..) | Expr::Or(..) | Expr::If(..) | Expr::InstanceOf(..) | Expr::Treat(..) | Expr::Lookup(..) | Expr::MapCtor(..) | Expr::SquareArray(_) | Expr::CurlyArray(_) => Some(false),
        Expr::Filter(_, p) if p.iter().all(no_down) => Some(false),
        Expr::SimpleMap(_, b) if no_down(b) => Some(false),
        _ => None,
    };
    let Some(takes) = takes else { return Shape::Hold };
    let kids = e.parts();
    let moving: Vec<usize> = (0..kids.len()).filter(|i| !still(kids[*i])).collect();
    let [i] = moving.as_slice() else { return Shape::Hold };
    let inner = kids[*i].clone();
    // a conditional operand is the conditional of two such expressions
    if let Expr::If(c, a, b) = &inner {
        if still(c) && !matches!(e, Expr::And(..) | Expr::Or(..)) {
            let with = |x: &Expr| {
                let mut e = e.clone();
                *e.parts_mut()[*i] = x.clone();
                let s = shape(&e, at_root, atomized);
                (e, Rc::new(s))
            };
            return Shape::If((**c).clone(), with(a), with(b));
        }
    }
    // a condition's nodes are asked only whether there are any
    let asked = matches!(e, Expr::And(..) | Expr::Or(..)) || matches!(e, Expr::If(..)) && *i == 0;
    let s = match path(&inner).filter(of_nodes) {
        Some(p) if asked && (at_root || !rooted(&inner)) => Shape::Fold(F::Exists, p, Expr::Empty),
        _ => shape(&inner, at_root, takes),
    };
    // a value that keeps streamed nodes is not given to what might look into
    // them: their trees are there, but not beside one another
    let grounded = match &s {
        Shape::Items(_) => takes,
        Shape::OwnText | Shape::Fold(..) | Shape::Operand { .. } | Shape::InstanceOf(..) | Shape::Quantified { .. } | Shape::Let(..) => true,
        Shape::LetIn(..) | Shape::Base(..) | Shape::Collation(..) | Shape::If(..) | Shape::Still | Shape::Hold => false,
    };
    if !grounded {
        return Shape::Hold;
    }
    let mut rest = e.clone();
    *rest.parts_mut()[*i] = Expr::Global(HOLE.to_string());
    Shape::Operand { e: inner, shape: Rc::new(s), atomized: takes, rest }
}

// ---------------------------------------------------------------------
// the nodes of a path, one by one

struct Walk<'p> {
    path: &'p Path,
    level: usize,
    /// The steps whose elements are open, and of each step how many nodes
    /// its test has passed in the element open now.
    matched: usize,
    places: Vec<Vec<usize>>,
}

impl<'p> Walk<'p> {
    fn new(path: &'p Path, level: usize) -> Walk<'p> {
        Walk { path, level, matched: 0, places: path.steps.iter().map(|(_, p)| vec![0; p.len()]).collect() }
    }

    /// The next node selected from the element open at LEVEL; None once that
    /// element has ended. The one found last must have been finished.
    fn next(&mut self, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<Option<Found>> {
        loop {
            if cur.consumed(self.level) {
                return Ok(None);
            }
            let Some(e) = cur.next()? else { return Ok(None) };
            let last = self.path.steps.len() - 1;
            if matches!(e, Event::End) {
                self.matched = self.matched.min(cur.open.len().saturating_sub(self.level));
                continue;
            }
            let k = if self.path.deep { self.matched.min(last) } else { self.matched };
            let element = matches!(e, Event::Start(_));
            // below the steps matched, a descendant step looks at every node
            let beside = cur.open.len() - element as usize == self.level + self.matched;
            if !(beside || self.path.deep && k == last) {
                cur.finish(cur.open.len())?;
                continue;
            }
            if self.selects(k, &e, cur, cx)? {
                if k == last {
                    return Ok(Some(if element { Found::Element(cur.open.len()) } else { Found::Leaf(e) }));
                }
                if element {
                    self.matched = k + 1;
                    for p in &mut self.places[k + 1..] {
                        p.iter_mut().for_each(|n| *n = 0);
                    }
                }
            } else if element && !(self.path.deep && k == last) {
                cur.finish(cur.open.len())?;
            }
        }
    }

    fn selects(&mut self, k: usize, e: &Event, cur: &Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<bool> {
        let (test, preds) = &self.path.steps[k];
        let arena = TreeArena::new();
        if preds.is_empty() {
            return Ok(match (e, test) {
                // the commonest, with no tree made
                (Event::Start(t), NodeTest::Name(n)) => n.admits(&t.name),
                (_, NodeTest::Name(_)) => false,
                (Event::Text(..), NodeTest::Kind(k)) => matches!(k, KindT::Text | KindT::AnyNode),
                (Event::Start(_), _) => test.matches(Axis::Child, cur.skeleton(cur.open.len(), &arena)?),
                _ => test.matches(Axis::Child, cur.leaf(e, &arena)?),
            });
        }
        if let (Event::Start(t), NodeTest::Name(n)) = (e, test) {
            if !n.admits(&t.name) {
                return Ok(false);
            }
        }
        scoped(cx, &arena, |cx| {
            let node = match e {
                Event::Start(_) => cur.skeleton(cur.open.len(), &arena)?,
                _ => cur.leaf(e, &arena)?,
            };
            if !test.matches(Axis::Child, node) {
                return Ok(false);
            }
            for (i, p) in preds.iter().enumerate() {
                self.places[k][i] += 1;
                if !crate::eval::predicate_in(p, &cx.with_focus(Focus { item: Some(Item::Node(node)), position: self.places[k][i], size: UNKNOWN }))? {
                    return Ok(false);
                }
            }
            Ok(true)
        })
    }
}

// ---------------------------------------------------------------------
// the scopes

/// BODY in a dynamic context of its own over ARENA, seeing CX's values.
fn scoped<'s, 'd: 's, T>(cx: &Cx<'_, 'd>, arena: &'s TreeArena, body: impl FnOnce(&Cx<'_, 's>) -> XdmResult<T>) -> XdmResult<T> {
    let d = cx.dynx().scope(arena);
    let captured: Vec<Seq<'s>> = cx.frame.captured.to_vec();
    let frame = Frame { locals: RefCell::new(cx.frame.locals.borrow().clone()), captured: &captured, dynx: &d };
    let focus: Focus<'s> = cx.focus.clone();
    let r = body(&Cx::new(focus, &frame));
    r.and_then(|v| cx.dynx().unscope(&d, arena).map(|()| v))
}

/// V, of a scope over ARENA, as a value of the scope around it, D: the trees
/// it has nodes of are D's arena's from now on.
pub(crate) fn leave<'d>(v: &Seq<'_>, arena: &TreeArena, d: &Dyn<'d>) -> XdmResult<Seq<'d>> {
    v.iter().map(|i| leave_item(i, arena, d)).collect()
}

fn leave_item<'d>(i: &Item<'_>, arena: &TreeArena, d: &Dyn<'d>) -> XdmResult<Item<'d>> {
    let lost = || XdmError::new("XDMK0001", "a value of a streamed node's scope cannot leave it");
    Ok(match i {
        Item::Atomic(a) => Item::Atomic(a.clone()),
        Item::Node(n) => {
            let ptr: *const Document = n.document();
            let outer = d.arena.ok_or_else(lost)?;
            let home = match arena.rc(ptr) {
                Some(rc) => outer.find(ptr).unwrap_or_else(|| outer.alloc(rc)),
                None => d.home(ptr).ok_or_else(lost)?,
            };
            Item::Node(home.node_ref(n.document_order()))
        }
        Item::Map(m) => {
            let mut out = rt::XMap::default();
            for (k, v) in m.entries.iter() {
                out.entries.push((k.clone(), leave(v, arena, d)?));
            }
            rt::map_item(out)
        }
        Item::Array(a) => rt::array_item(a.iter().map(|m| leave(m, arena, d)).collect::<XdmResult<_>>()?),
        Item::Function(f) => Item::Function(Rc::new(rt::FnItem { id: f.id, arity: f.arity, name: f.name.clone(), captured: f.captured.iter().map(|v| leave(v, arena, d)).collect::<XdmResult<_>>()? })),
    })
}

/// WORK over each node of a walk, in scopes; false from it: no more.
trait EachNode {
    fn node(&mut self, found: Found, n: usize, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<bool>;
}

fn each(path: &Path, level: usize, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>, work: &mut dyn EachNode) -> R {
    let mut walk = Walk::new(path, level);
    let mut n = 0;
    let mut found = walk.next(cur, cx)?;
    // while little has been read the trees are the enclosing scope's, which
    // an element among many is small in
    let from = cur.taken;
    let limit = cx.dynx().xsl.scope_bytes.0.get();
    let run = |cx: &Cx<'_, '_>, from: u64, found: &mut Option<Found>, walk: &mut Walk<'_>, n: &mut usize, cur: &mut Cursor<'_>, work: &mut dyn EachNode| -> XdmResult<bool> {
        while let Some(f) = found.take() {
            let depth = match &f {
                Found::Element(l) => Some(*l),
                Found::Leaf(_) => None,
            };
            *n += 1;
            let more = work.node(f, *n, cur, cx)?;
            if let Some(l) = depth {
                cur.finish(l)?;
            }
            if !more {
                return Ok(false);
            }
            *found = walk.next(cur, cx)?;
            if cur.taken - from >= limit {
                break;
            }
        }
        Ok(true)
    };
    let mut more = run(cx, from, &mut found, &mut walk, &mut n, cur, work)?;
    while more && found.is_some() {
        let arena = TreeArena::new();
        let from = cur.taken;
        more = scoped(cx, &arena, |cx| run(cx, from, &mut found, &mut walk, &mut n, cur, work))?;
    }
    cur.finish(level)
}

fn arena<'d>(d: &Dyn<'d>) -> XdmResult<&'d TreeArena> {
    d.arena.ok_or_else(|| XdmError::new("XDMK0001", "no arena to construct a node in"))
}

/// A path's later stages as its nodes come: the items each has passed, and
/// the numbers and the grounded operands they are asked for once.
struct Stages<'p> {
    path: &'p Path,
    places: Vec<usize>,
    from: Vec<f64>,
    to: Vec<f64>,
    /// The document's order: what was made before it is before it.
    order: u64,
    /// No later node can add anything: a later stage's operand still can.
    done: bool,
}

impl<'p> Stages<'p> {
    fn new(path: &'p Path, cur: &Cursor<'_>) -> Stages<'p> {
        let n = path.rest.len();
        Stages { path, places: vec![0; n], from: vec![0.0; n], to: vec![f64::INFINITY; n], order: cur.order, done: false }
    }

    /// The numbers the stages go by; and what comes before the first node.
    fn begin<'s>(&mut self, cx: &Cx<'_, 's>) -> XdmResult<Seq<'s>> {
        let number = |e: &Expr| -> XdmResult<f64> {
            match atoms(e.eval(cx)?)?.as_slice() {
                [a] => Ok((rt::number(a) + 0.5).floor()),
                v => Err(XdmError::new("XPTY0004", format!("a position is {} values, not one", v.len()))),
            }
        };
        for (k, r) in self.path.rest.iter().enumerate() {
            match r {
                Rest::Between(from, n) => {
                    self.from[k] = number(from)?;
                    if let Some(n) = n {
                        self.to[k] = self.from[k] + number(n)?;
                    }
                }
                Rest::Insert(at, _) | Rest::Into(at, _) => self.from[k] = number(at)?.max(1.0),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for (k, r) in self.path.rest.iter().enumerate() {
            let before = match r {
                Rest::Beside(e, false) => e.eval(cx)?,
                Rest::Into(_, e) => e.eval(cx)?.into_iter().take(self.from[k] as usize - 1).collect(),
                Rest::Union(e) => self.others(e, true, cx)?,
                Rest::Except(e) => {
                    self.others(e, true, cx)?;
                    continue;
                }
                _ => continue,
            };
            // an earlier stage's are before a later one's
            let mut made = self.through(k + 1, before, cx)?;
            made.extend(out);
            out = made;
        }
        Ok(out)
    }

    /// A set operator's other operand: its nodes from before this document
    /// was, or from since.
    fn others<'s>(&self, e: &Expr, before: bool, cx: &Cx<'_, 's>) -> XdmResult<Seq<'s>> {
        let v = Expr::Union(Box::new(e.clone()), Box::new(Expr::Empty)).eval(cx)?;
        Ok(v.into_iter().filter(|i| i.as_node().is_some_and(|n| (n.order_key().0 < self.order) == before)).collect())
    }

    /// What comes after the last node.
    fn end<'s>(&mut self, cx: &Cx<'_, 's>) -> XdmResult<Seq<'s>> {
        let mut out = Vec::new();
        for (k, r) in self.path.rest.iter().enumerate() {
            let after = match r {
                Rest::Beside(e, true) => e.eval(cx)?,
                Rest::Into(_, e) => e.eval(cx)?.into_iter().skip(self.from[k] as usize - 1).collect(),
                Rest::Insert(_, e) if (self.places[k] as f64) < self.from[k] => e.eval(cx)?,
                Rest::Union(e) => self.others(e, false, cx)?,
                Rest::Cardinality(f) => {
                    let n = self.places[k];
                    let (fine, code) = match f {
                        F::OneOrMore => (n > 0, "FORG0004"),
                        F::ZeroOrOne => (n < 2, "FORG0003"),
                        _ => (n == 1, "FORG0005"),
                    };
                    if !fine {
                        return Err(XdmError::new(code, format!("a sequence of {n} items")));
                    }
                    continue;
                }
                _ => continue,
            };
            out.extend(self.through(k + 1, after, cx)?);
        }
        Ok(out)
    }

    /// ITEMS through the stages from K on.
    fn through<'s>(&mut self, k: usize, mut items: Seq<'s>, cx: &Cx<'_, 's>) -> XdmResult<Seq<'s>> {
        let path = self.path;
        for (k, r) in path.rest.iter().enumerate().skip(k) {
            let mut next: Seq<'s> = Vec::new();
            // several context nodes of one tree may be inside one another: a
            // step from them is the path's, each node once and in order
            if let (Rest::Steps(e), true) = (r, items.len() > 1 && items.iter().all(|i| i.as_node().is_some())) {
                items = with_operand(items, &Expr::Path(vec![Expr::Global(HOLE.to_string()), e.clone()]), cx)?;
                continue;
            }
            for it in items {
                self.places[k] += 1;
                let n = self.places[k];
                let focus = || Focus { item: Some(it.clone()), position: n, size: UNKNOWN };
                match r {
                    Rest::Steps(e) => next.extend(e.eval(&cx.with_focus(Focus { item: Some(it.clone()), position: 1, size: 1 }))?),
                    Rest::Map(e) => next.extend(e.eval(&cx.with_focus(focus()))?),
                    Rest::For(e) => next.extend(cx.bind(vec![it], || e.eval(cx))?),
                    Rest::Filter(e) => {
                        if crate::eval::predicate_in(e, &cx.with_focus(focus()))? {
                            next.push(it);
                        }
                    }
                    Rest::Between(..) => {
                        if n as f64 >= self.from[k] && (n as f64) < self.to[k] {
                            next.push(it);
                        }
                    }
                    Rest::Without(e) => {
                        let gone = atoms(e.eval(cx)?)?;
                        if !gone.iter().any(|a| rt::number(a) == n as f64) {
                            next.push(it);
                        }
                    }
                    Rest::First => {
                        if n == 1 {
                            next.push(it);
                            // unless all of them are counted
                            self.done = !path.rest[..k].iter().any(|r| matches!(r, Rest::Cardinality(_)));
                        }
                    }
                    Rest::Insert(_, e) => {
                        if n as f64 == self.from[k] {
                            next.extend(e.eval(cx)?);
                        }
                        next.push(it);
                    }
                    Rest::Beside(..) | Rest::Union(_) | Rest::Except(_) | Rest::Into(..) | Rest::Cardinality(_) | Rest::Outermost => next.push(it),
                }
            }
            items = next;
        }
        Ok(items)
    }

    /// What the path makes of one node it found.
    fn of<'s>(&mut self, found: Found, cur: &mut Cursor<'_>, cx: &Cx<'_, 's>) -> XdmResult<Seq<'s>> {
        let p = self.path;
        let arena = arena(cx.dynx())?;
        // a node selected inside the one found is in its tree
        let inside = p.deep && matches!(found, Found::Element(_)) && !matches!(p.rest.first(), Some(Rest::Outermost));
        // is only its start tag asked for?
        let tag = !inside
            && match p.rest.first() {
                Some(Rest::Steps(e) | Rest::Map(e)) => still(e),
                _ => false,
            };
        let node = match &found {
            Found::Leaf(e) => cur.leaf(e, arena)?,
            Found::Element(l) if tag => cur.skeleton(*l, arena)?,
            Found::Element(l) => {
                // an item that is the document element is the document
                if *l <= 1 {
                    note(cx, "the document element", At { level: *l });
                }
                cur.whole(*l, arena)?
            }
        };
        let mut items: Seq<'s> = vec![Item::Node(node)];
        if inside {
            let (test, preds) = &p.steps[p.steps.len() - 1];
            items = Expr::Step { axis: Axis::DescendantOrSelf, test: test.clone(), preds: preds.clone() }.eval(&cx.with_focus(Focus::of_node(node)))?;
        }
        self.through(0, items, cx)
    }
}

/// What takes the results of a path, of one lifetime with their scope; false:
/// it wants no more.
type Use<'u> = &'u mut dyn for<'s> FnMut(Seq<'s>, &Cx<'_, 's>) -> XdmResult<bool>;

/// The results of a path each given to USE, in a scope.
struct Results<'p, 'u, 'q> {
    stages: &'q mut Stages<'p>,
    use_: Use<'u>,
}

impl EachNode for Results<'_, '_, '_> {
    fn node(&mut self, found: Found, _: usize, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<bool> {
        let v = self.stages.of(found, cur, cx)?;
        Ok((self.use_)(v, cx)? && !self.stages.done)
    }
}

/// Every result of P, in order, in parts: USE answers whether it wants more.
fn each_result(p: &Path, level: usize, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>, use_: Use<'_>) -> R {
    let mut stages = Stages::new(p, cur);
    let first = stages.begin(cx)?;
    let mut more = first.is_empty() || use_(first, cx)?;
    if more && !stages.done {
        let mut wants = true;
        each(p, level, cur, cx, &mut Results { stages: &mut stages, use_: &mut |v, cx| {
            wants = use_(v, cx)?;
            Ok(wants)
        } })?;
        more = wants;
    } else {
        cur.finish(level)?;
    }
    // what a later stage adds comes after a first item too
    if more {
        let last = stages.end(cx)?;
        if !last.is_empty() {
            use_(last, cx)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------
// the values

/// The level a node is open at: what is evaluated in its focus.
#[derive(Clone, Copy)]
struct At {
    level: usize,
}

fn note(cx: &Cx<'_, '_>, what: &'static str, at: At) {
    cx.dynx().xsl.streamed.borrow_mut().held.push((what, at.level));
}

/// CX with its node whole.
fn held<'a, 'd>(what: &'static str, at: At, cur: &mut Cursor<'_>, cx: &Cx<'a, 'd>) -> XdmResult<Cx<'a, 'd>> {
    if cur.consumed(at.level) {
        return Err(XdmError::new("XDMK0001", format!("a streamed node consumed twice, the second time by {what}")));
    }
    note(cx, what, at);
    let node = cur.whole(at.level, arena(cx.dynx())?)?;
    Ok(cx.with_focus(Focus { item: Some(Item::Node(node)), position: cx.focus.position, size: cx.focus.size }))
}

fn atoms(v: Seq<'_>) -> XdmResult<Vec<AtomicValue>> {
    Ok(atomize(v)?.into_iter().filter_map(|i| if let Item::Atomic(a) = i { Some(a) } else { None }).collect())
}

fn value<'d>(e: &Expr, atomized: bool, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let d = cx.dynx();
    let s = d.xsl.shapes.borrow().get(&(e as *const Expr as usize, at.level == 0, atomized)).cloned();
    let s = match s {
        Some(s) => s,
        None => {
            let s = Rc::new(shape(e, at.level == 0, atomized));
            d.xsl.shapes.borrow_mut().insert((e as *const Expr as usize, at.level == 0, atomized), Rc::clone(&s));
            s
        }
    };
    let prev = d.xsl.current.replace(cx.focus.item.clone());
    let r = shaped(e, &s, atomized, at, cur, cx);
    *d.xsl.current.borrow_mut() = prev;
    r
}

fn shaped<'d>(e: &Expr, s: &Shape, atomized: bool, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let d = cx.dynx();
    match s {
        Shape::Still => e.eval(cx),
        Shape::Hold => {
            let cx = held(name_of(e), at, cur, cx)?;
            let prev = d.xsl.current.replace(cx.focus.item.clone());
            let r = e.eval(&cx);
            *d.xsl.current.borrow_mut() = prev;
            r
        }
        Shape::OwnText => {
            if cur.consumed(at.level) {
                return Err(XdmError::new("XDMK0001", "a streamed node consumed twice, the second time for its text"));
            }
            let mut text = String::new();
            while let Some(e) = cur.next()? {
                if let Event::Text(t, _) = &e {
                    text.push_str(t);
                }
                if at.level > 0 && cur.open.len() < at.level {
                    break;
                }
            }
            Ok(vec![Item::Atomic(AtomicValue::UntypedAtomic(text.as_str().into()))])
        }
        Shape::Base(b, e, s) => {
            let prev = d.base.replace(Some(b.clone()));
            let r = shaped(e, s, atomized, at, cur, cx);
            *d.base.borrow_mut() = prev;
            r
        }
        Shape::Collation(c, e, s) => {
            let prev = d.default_collation.replace(Some(c.clone()));
            let r = shaped(e, s, atomized, at, cur, cx);
            *d.default_collation.borrow_mut() = prev;
            r
        }
        Shape::If(c, a, b) => {
            let (e, s) = if crate::funcs::ebv(&c.eval(cx)?)? { a } else { b };
            shaped(e, s, atomized, at, cur, cx)
        }
        Shape::InstanceOf(p, one, occ) => {
            let (mut n, mut all) = (0, true);
            each_result(p, at.level, cur, cx, &mut |v, cx| {
                for i in v {
                    n += 1;
                    all = all && crate::funcs::ebv(&one.eval(&cx.with_focus(Focus { item: Some(i), position: 1, size: 1 }))?)?;
                }
                Ok(all && (n < 2 || occ.admits(2)))
            })?;
            Ok(vec![Item::Atomic(AtomicValue::Boolean(all && occ.admits(n)))])
        }
        Shape::Quantified { every, path, holds } => {
            let mut r = *every;
            each_result(path, at.level, cur, cx, &mut |v, cx| {
                for i in v {
                    r = crate::funcs::ebv(&cx.bind(vec![i], || holds.eval(cx))?)?;
                    if r != *every {
                        return Ok(false);
                    }
                }
                Ok(true)
            })?;
            Ok(vec![Item::Atomic(AtomicValue::Boolean(r))])
        }
        Shape::Let(v, s, body) => {
            let v = shaped(v, s, false, at, cur, cx)?;
            cx.bind(v, || body.eval(cx))
        }
        Shape::LetIn(v, body, s) => {
            let v = v.eval(cx)?;
            cx.bind(v, || shaped(body, s, atomized, at, cur, cx))
        }
        Shape::Items(p) => {
            let mut out: Seq<'d> = Vec::new();
            each_result(p, at.level, cur, cx, &mut |v, inner| {
                if atomized {
                    out.extend(atoms(v)?.into_iter().map(Item::Atomic));
                } else {
                    let a = arena(inner.dynx())?;
                    out.extend(leave(&v, a, d)?);
                }
                Ok(true)
            })?;
            Ok(out)
        }
        Shape::Fold(f, p, call) => fold(f, p, call, at, cur, cx),
        Shape::Operand { e, shape, atomized, rest } => {
            let mut v = shaped(e, shape, *atomized, at, cur, cx)?;
            if *atomized {
                v = atomize(v)?;
            }
            with_operand(v, rest, cx)
        }
    }
}

/// REST evaluated with V its [`HOLE`].
fn with_operand<'d>(v: Seq<'d>, rest: &Expr, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let d = cx.dynx();
    let prev = d.globals.borrow_mut().insert(HOLE.to_string(), v);
    let r = rest.eval(cx);
    let mut g = d.globals.borrow_mut();
    match prev {
        Some(p) => g.insert(HOLE.to_string(), p),
        None => g.remove(HOLE),
    };
    r
}

/// What a held expression is called in [`Streamed::held`].
fn name_of(e: &Expr) -> &'static str {
    match e {
        Expr::ContextItem => "the context item",
        Expr::Call(b, _) => crate::funcs::id_name(b.id).map_or("a function", |(_, l)| l),
        Expr::Path(_) | Expr::Step { .. } => "a path",
        Expr::Union(..) | Expr::Intersect(..) | Expr::Except(..) => "a set operator",
        Expr::Filter(..) => "a filter",
        Expr::SimpleMap(..) => "a map operator",
        Expr::Seq(_) => "a sequence",
        Expr::Quant { .. } => "a quantified expression",
        Expr::For(..) | Expr::Let(..) => "a binding",
        Expr::Xq(_) => "a stylesheet function",
        Expr::Ext(x) => match x.part() {
            Some(Part::Call(f, _)) => f,
            _ => "an expression",
        },
        _ => "an operator",
    }
}

/// F over P's results, a chunk of them at a time folded into what those
/// before came to: fn:sum((S, chunk)) adds them in the order fn:sum of all of
/// them does, and so do the other two.
fn fold<'d>(f: &F, p: &Path, call: &Expr, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let boolean = |b: bool| -> Seq<'d> { vec![Item::Atomic(AtomicValue::Boolean(b))] };
    match f {
        F::Count | F::Exists | F::Empty => {
            let mut n = 0usize;
            each_result(p, at.level, cur, cx, &mut |v, _| {
                n += v.len();
                Ok(matches!(f, F::Count) || n == 0)
            })?;
            Ok(match f {
                F::Count => rt::integer(n as i64),
                F::Exists => boolean(n > 0),
                _ => boolean(n == 0),
            })
        }
        _ => {
            const CHUNK: usize = 1024;
            let items = |v: Vec<AtomicValue>| -> Seq<'d> { v.into_iter().map(Item::Atomic).collect() };
            let apply = |v: Vec<AtomicValue>| with_operand(items(v), call, cx);
            let mut kept: Vec<AtomicValue> = Vec::new();
            let mut n = 0usize;
            // fn:avg is its sum over its count, an untyped value a double
            // (rt::fn_avg_body)
            let averages = matches!(f, F::Avg);
            let part = |v: Vec<AtomicValue>| -> XdmResult<Vec<AtomicValue>> {
                if !averages && !matches!(f, F::Sum) {
                    return atoms(apply(v)?);
                }
                let v = v.into_iter().map(|a| if matches!(a, AtomicValue::UntypedAtomic(_)) { rt::coerce::cast_atomic(a, "double") } else { Ok(a) }).collect::<XdmResult<Vec<_>>>()?;
                atoms(rt::fn_sum_body(&items(v))?)
            };
            each_result(p, at.level, cur, cx, &mut |v, _| {
                let a = atoms(v)?;
                n += a.len();
                kept.extend(a);
                if kept.len() >= CHUNK {
                    kept = part(std::mem::take(&mut kept))?;
                }
                Ok(true)
            })?;
            if averages && n >= CHUNK {
                return rt::arith(&items(part(kept)?), &rt::integer(n as i64), rt::Arith::Div, false);
            }
            apply(kept)
        }
    }
}

// ---------------------------------------------------------------------
// the instructions

/// Are I's expressions motionless and its constructors in its own focus too?
fn still_instr(i: &Instr) -> bool {
    let opt = |e: &Option<Expr>| e.as_ref().is_none_or(still);
    let avt = |a: &Avt| a.0.iter().all(|p| matches!(p, AvtPart::Lit(_)) || matches!(p, AvtPart::Expr(e) | AvtPart::First(e) if still(e)));
    let oavt = |a: &Option<Avt>| a.as_ref().is_none_or(avt);
    let body = |b: &[Instr]| b.iter().all(still_instr);
    let value = |v: &Value| match v {
        Value::Select(e) => still(e),
        Value::Content(b, _) => body(b),
        Value::Empty => true,
    };
    let params = |p: &[WithParam]| p.iter().all(|p| value(&p.value));
    let code = |c: &ErrorCode| c.as_ref().is_none_or(|c| avt(&c.0));
    match i {
        Instr::Text(_) | Instr::Fail(..) => true,
        Instr::Tvt(a) => avt(a),
        Instr::ValueOf { select, body: b, separator, .. } => opt(select) && body(b) && oavt(separator),
        Instr::DisableEscaping(i) => still_instr(i),
        Instr::Sequence(e) => still(e),
        Instr::CopyOf { select, .. } => still(select),
        // an attribute set's attributes are motionless or the set is not
        // streamable
        Instr::Literal(l) => l.attrs.iter().all(|(_, a)| avt(a)) && body(&l.body),
        Instr::Element { name, namespace, body: b, .. } => avt(name) && oavt(namespace) && body(b),
        Instr::Attribute { name, namespace, select, separator, body: b, .. } => avt(name) && oavt(namespace) && opt(select) && oavt(separator) && body(b),
        Instr::Comment { select, body: b } => opt(select) && body(b),
        Instr::Pi { name, select, body: b } | Instr::Namespace { name, select, body: b } => avt(name) && opt(select) && body(b),
        Instr::Document { body: b, .. } | Instr::WherePopulated(b) | Instr::Map(b) | Instr::Block(b) => body(b),
        Instr::Copy { select: None, body: b, .. } => body(b),
        Instr::Copy { select: Some(e), .. } => still(e),
        Instr::If(t, b) => still(t) && body(b),
        Instr::Choose(w, o) => w.iter().all(|(t, b)| still(t) && body(b)) && o.as_ref().is_none_or(|o| body(o)),
        // the body has a focus of its own
        Instr::ForEach { select, .. } | Instr::ForEachGroup { select, .. } | Instr::Iterate { select, .. } | Instr::AnalyzeString { select, .. } => still(select),
        Instr::Let { value: v, body: b, .. } => value(v) && body(b),
        Instr::ApplyTemplates { select, params: p, .. } => select.as_ref().is_some_and(still) && params(p),
        Instr::CallTemplate { params: p, .. } => params(p),
        Instr::ApplyImports { .. } | Instr::NextMatch { .. } => false,
        Instr::Number(n) => n.value.as_ref().is_some_and(still),
        Instr::Message { select, body: b, terminate, code: c } => opt(select) && body(b) && avt(terminate) && code(c),
        Instr::ResultDocument { href, format, attrs, body: b, .. } => oavt(href) && oavt(format) && attrs.iter().all(|(_, a)| avt(a)) && body(b),
        Instr::Try { body: b, catches } => body(b) && catches.iter().all(|(_, c)| body(c)),
        Instr::NextIteration { params: p } => params(p),
        Instr::Break { select, body: b } => opt(select) && body(b),
        Instr::Conditional(v) => v.iter().all(|(_, i)| still_instr(i)),
        Instr::MapEntry { key, select, body: b } => still(key) && opt(select) && body(b),
        Instr::PerformSort { select, body: b, .. } => opt(select) && body(b),
        Instr::SourceDocument { href, .. } => avt(href),
        Instr::Assert { test, select, body: b, code: c } => still(test) && opt(select) && body(b) && code(c),
        Instr::Evaluate(_) | Instr::Merge(_) => false,
    }
}

/// A sequence constructor evaluated with the node open at AT its focus, CX's
/// item that node's skeleton: of its instructions one may consume.
fn constructor(body: &[Instr], at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>, out: &mut Builder) -> R {
    let d = cx.dynx();
    let key = body.as_ptr() as usize;
    let known = d.xsl.moving.borrow().get(&(key, body.len())).copied();
    let moving = known.unwrap_or_else(|| {
        let n = body.iter().filter(|i| !still_instr(i)).count();
        d.xsl.moving.borrow_mut().insert((key, body.len()), n);
        n
    });
    match moving {
        0 => exec::run(body, cx, out),
        1 => {
            for i in body {
                if still_instr(i) {
                    exec::instr(i, cx, out)?;
                } else {
                    consume(i, at, cur, cx, out)?;
                }
            }
            Ok(())
        }
        _ => exec::run(body, &held("several instructions", at, cur, cx)?, out),
    }
}

/// A string value made of a select or a constructor (XSLT 3.0 §5.7.2).
fn text_of(select: &Option<Expr>, body: &[Instr], separator: Option<&str>, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<String> {
    let Some(e) = select else {
        let v = collected(cx, |out| constructor(body, at, cur, cx, out))?;
        return exec::simple(v, separator.unwrap_or(""));
    };
    let separator = separator.unwrap_or(" ");
    let p = if at.level > 0 && rooted(e) || still(e) { None } else { path(e) };
    let Some(p) = p else {
        // adjacent text nodes are one before anything is atomized
        return exec::simple(value(e, !selects_text(e), at, cur, cx)?, separator);
    };
    // the same, an item at a time: text nodes that follow one another joined
    // as they are, an empty one nothing
    let (mut text, mut any, mut in_text) = (String::new(), false, false);
    let prev = cx.dynx().xsl.current.replace(cx.focus.item.clone());
    let r = each_result(&p, at.level, cur, cx, &mut |v, _| {
        for i in exec::flat(v) {
            let is_text = i.as_node().is_some_and(|n| n.kind() == NodeKind::Text);
            let s = if is_text { i.string_value()? } else { i.atomize()?.string_value() };
            if is_text && s.is_empty() {
                continue;
            }
            if any && !(is_text && in_text) {
                text.push_str(separator);
            }
            text.push_str(&s);
            (any, in_text) = (true, is_text);
        }
        Ok(true)
    });
    *cx.dynx().xsl.current.borrow_mut() = prev;
    r.map(|()| text)
}

/// May E's value hold a text node?
fn selects_text(e: &Expr) -> bool {
    match e {
        Expr::Step { axis: Axis::DescendantOrSelf, test: NodeTest::Kind(KindT::AnyNode), preds } if preds.is_empty() => false,
        Expr::Step { test: NodeTest::Kind(KindT::Text | KindT::AnyNode), .. } => true,
        Expr::Ext(x) => match x.part() {
            Some(Part::Base(_, e) | Part::Collation(_, e)) => selects_text(e),
            Some(Part::Call(_, args)) => args.iter().any(selects_text),
            None => true,
        },
        other => other.parts().iter().any(|c| selects_text(c)),
    }
}

/// The effective boolean value of T, which consumes.
fn truth(t: &Expr, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<bool> {
    let p = if at.level > 0 && rooted(t) { None } else { path(t).filter(of_nodes) };
    match p {
        Some(p) => {
            let prev = cx.dynx().xsl.current.replace(cx.focus.item.clone());
            let v = fold(&F::Exists, &p, &Expr::Empty, at, cur, cx);
            *cx.dynx().xsl.current.borrow_mut() = prev;
            crate::funcs::ebv(&v?)
        }
        None => crate::funcs::ebv(&value(t, false, at, cur, cx)?),
    }
}

/// What BODY writes, as a sequence (exec::seq_ctor's).
fn collected<'d>(cx: &Cx<'_, 'd>, body: impl FnOnce(&mut Builder) -> R) -> XdmResult<Seq<'d>> {
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    b.set_temporary(true);
    body(&mut b)?;
    b.finish_items(arena(cx.dynx())?, None)
}

/// I, which consumes the node open at AT.
fn consume(i: &Instr, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>, out: &mut Builder) -> R {
    let d = cx.dynx();
    match i {
        Instr::Literal(l) if l.attrs.iter().all(|(_, a)| still_avt(a)) => {
            exec::start_literal(l, cx, out)?;
            constructor(&l.body, at, cur, cx, out)?;
            out.end_element();
            Ok(())
        }
        Instr::Element { name, namespace, ns, sets, body, inherit } if still_avt(name) && namespace.as_ref().is_none_or(still_avt) => {
            out.start_element(exec::element_name(name, namespace, ns, cx)?);
            if !inherit {
                out.not_inherited();
            }
            exec::apply_sets(sets, cx, out, 0)?;
            constructor(body, at, cur, cx, out)?;
            out.end_element();
            Ok(())
        }
        Instr::Copy { select: None, body, copy_namespaces, sets } => match cx.focus.item.as_ref() {
            Some(Item::Node(n)) if n.kind() == NodeKind::Element => {
                exec::start_copy(out, *n, *copy_namespaces);
                exec::apply_sets(sets, cx, out, 0)?;
                constructor(body, at, cur, cx, out)?;
                out.end_element();
                Ok(())
            }
            Some(Item::Node(n)) if n.kind() == NodeKind::Document => {
                let opened = out.start_document_of(*n);
                out.begin_document_content();
                constructor(body, at, cur, cx, out)?;
                out.end_document_content();
                if opened {
                    out.end_document();
                }
                Ok(())
            }
            _ => exec::instr(i, cx, out),
        },
        Instr::If(t, body) if still(t) => {
            if exec::ebv(t, cx)? {
                constructor(body, at, cur, cx, out)?;
            }
            Ok(())
        }
        Instr::If(t, body) if body.iter().all(still_instr) => {
            if truth(t, at, cur, cx)? {
                exec::run(body, cx, out)?;
            }
            Ok(())
        }
        // the first test may consume, when nothing after it does
        Instr::Choose(whens, otherwise) if whens.iter().skip(1).all(|(t, _)| still(t)) && whens.iter().all(|(_, b)| b.iter().all(still_instr)) && otherwise.as_ref().is_none_or(|o| o.iter().all(still_instr)) => {
            for (t, body) in whens {
                if if still(t) { exec::ebv(t, cx)? } else { truth(t, at, cur, cx)? } {
                    return exec::run(body, cx, out);
                }
            }
            otherwise.as_ref().map_or(Ok(()), |o| exec::run(o, cx, out))
        }
        Instr::Copy { select: Some(e), body, copy_namespaces, sets } => match (path(e).filter(|p| p.rest.is_empty() && !p.deep), at.level > 0 && rooted(e)) {
            (Some(p), false) => loop_over(&p, at, cur, cx, out, &mut Looping::Copy(body, *copy_namespaces, sets)),
            _ => hold(i, "copy", at, cur, cx, out),
        },
        Instr::Choose(whens, otherwise) if whens.iter().all(|(t, _)| still(t)) => {
            for (t, body) in whens {
                if exec::ebv(t, cx)? {
                    return constructor(body, at, cur, cx, out);
                }
            }
            otherwise.as_ref().map_or(Ok(()), |o| constructor(o, at, cur, cx, out))
        }
        Instr::Let { value: v, ty, body } => {
            let moving = !still_value(v);
            let val = if moving { variable(v, ty, at, cur, cx)? } else { exec::value(v, ty, cx)? };
            cx.bind(val, || if moving { exec::run(body, cx, out) } else { constructor(body, at, cur, cx, out) })
        }
        Instr::Block(body) => constructor(body, at, cur, cx, out),
        Instr::ValueOf { select, body, separator, compat: false } if separator.as_ref().is_none_or(still_avt) => {
            let sep = exec::opt_avt(separator, cx)?;
            let s = text_of(select, body, sep.as_deref(), at, cur, cx)?;
            out.text(&s);
            Ok(())
        }
        Instr::Comment { select, body } => {
            let s = text_of(select, body, None, at, cur, cx)?;
            out.comment(&rt::comment_text(&s));
            Ok(())
        }
        Instr::NextIteration { params } if params.iter().filter(|p| !still_value(&p.value)).count() == 1 => {
            let mut vals = Vec::new();
            for p in params {
                let v = if still_value(&p.value) { exec::value(&p.value, &p.ty, cx)? } else { variable(&p.value, &p.ty, at, cur, cx)? };
                vals.push((p.name.clone(), v));
            }
            *d.xsl.iterate_params.borrow_mut() = vals;
            Err(XdmError::new(ITERATE_NEXT, "xsl:next-iteration"))
        }
        Instr::Break { select, body } => {
            match select {
                Some(e) => each_item(e, at, cur, cx, out, &mut |v, out| push_items(out, v))?,
                None => constructor(body, at, cur, cx, out)?,
            }
            Err(XdmError::new(ITERATE_BREAK, "xsl:break"))
        }
        // the text made here, the rest the ordinary instruction's
        Instr::Attribute { name, namespace, ns, select, separator, body } if still_avt(name) && namespace.as_ref().is_none_or(still_avt) && separator.as_ref().is_none_or(still_avt) => {
            let sep = exec::opt_avt(separator, cx)?;
            let s = text_of(select, body, sep.as_deref(), at, cur, cx)?;
            written(&s, cx, out, |select| Instr::Attribute { name: name.clone(), namespace: namespace.clone(), ns: ns.clone(), select, separator: None, body: Vec::new() })
        }
        Instr::Pi { name, select, body } if still_avt(name) => {
            let s = text_of(select, body, None, at, cur, cx)?;
            written(&s, cx, out, |select| Instr::Pi { name: name.clone(), select, body: Vec::new() })
        }
        Instr::Try { body, catches } => exec::attempt(catches, cx, out, &mut |b| constructor(body, at, cur, cx, b)),
        Instr::WherePopulated(body) => exec::where_populated(cx, out, &mut |b| constructor(body, at, cur, cx, b)),
        Instr::Conditional(parts) if parts.iter().filter(|(_, i)| !still_instr(i)).count() == 1 => exec::conditional(parts, cx, out, &mut |i, b| constructor(std::slice::from_ref(i), at, cur, cx, b)),
        Instr::Document { body, .. } => {
            let opened = out.start_document();
            out.begin_document_content();
            constructor(body, at, cur, cx, out)?;
            out.end_document_content();
            if opened {
                out.end_document();
            }
            Ok(())
        }
        Instr::ForEachGroup { select, by, composite, collation: None, sorts, body } if sorts.is_empty() && !matches!(by, GroupBy::By(_)) && !out.at_sequence_top() && d.default_collation.borrow().is_none() => match (path(select), at.level > 0 && rooted(select)) {
            (Some(p), false) => {
                let mut g = Grouping { by, composite: *composite, body, stages: Stages::new(&p, cur), items: 0, groups: 0, open: None, ended: false, out };
                let first = g.stages.begin(cx)?;
                let grounded = !first.is_empty();
                if grounded {
                    return hold(i, "for-each-group", at, cur, cx, g.out);
                }
                each(&p, at.level, cur, cx, &mut g)?;
                let last = g.stages.end(cx)?;
                g.add(last, cx)?;
                g.close(cx)
            }
            _ => hold(i, "for-each-group", at, cur, cx, out),
        },
        Instr::CopyOf { select: Expr::ContextItem, copy_namespaces: true } if !out.at_sequence_top() => match cx.focus.item.as_ref() {
            Some(Item::Node(n)) => copy_out(*n, at, cur, cx, out),
            _ => exec::instr(i, cx, out),
        },
        Instr::CopyOf { select, copy_namespaces } => each_item(select, at, cur, cx, out, &mut |v, out| exec::copy_items(out, v, *copy_namespaces)),
        Instr::Sequence(e) => each_item(e, at, cur, cx, out, &mut |v, out| push_items(out, v)),
        Instr::ForEach { select, sorts, body } if sorts.is_empty() => match (path(select), at.level > 0 && rooted(select)) {
            (Some(p), false) if p.rest.is_empty() && !p.deep => {
                let saved = d.xsl.rule.replace(None);
                let r = loop_over(&p, at, cur, cx, out, &mut Looping::Each(body));
                *d.xsl.rule.borrow_mut() = saved;
                r
            }
            (Some(p), false) => {
                let saved = d.xsl.rule.replace(None);
                let r = over_results(&p, at, cur, cx, out, &mut |it, n, cx, out| exec::run(body, &cx.with_focus(Focus { item: Some(it), position: n, size: UNKNOWN }), out));
                *d.xsl.rule.borrow_mut() = saved;
                r
            }
            _ if matches!(select, Expr::ContextItem) => {
                let saved = d.xsl.rule.replace(None);
                let r = constructor(body, at, cur, &cx.with_focus(Focus { item: cx.focus.item.clone(), position: 1, size: 1 }), out);
                *d.xsl.rule.borrow_mut() = saved;
                r
            }
            // the items evaluated, and the body for each as ever
            _ => {
                let items = value(select, false, at, cur, cx)?;
                let (size, saved) = (items.len(), d.xsl.rule.replace(None));
                let r = items.into_iter().enumerate().try_for_each(|(k, it)| exec::run(body, &cx.with_focus(Focus { item: Some(it), position: k + 1, size }), out));
                *d.xsl.rule.borrow_mut() = saved;
                r
            }
        },
        Instr::Iterate { select, params, names, body, completion } if params.iter().all(|(v, _)| still_value(v)) && !out.at_sequence_top() => match (path(select), at.level > 0 && rooted(select)) {
            (Some(p), false) if p.rest.iter().all(|r| matches!(r, Rest::Steps(_) | Rest::Map(_) | Rest::Filter(_) | Rest::First | Rest::Outermost)) => iterate(&p, params, names, body, completion, at, cur, cx, out),
            _ => hold(i, "iterate", at, cur, cx, out),
        },
        Instr::ApplyTemplates { select, mode, params, sorts } if sorts.is_empty() && params.iter().all(|p| still_value(&p.value)) => {
            let p = match select {
                None => Some(Path { steps: vec![(NodeTest::Kind(KindT::AnyNode), Vec::new())], deep: false, rest: Vec::new() }),
                Some(e) if at.level > 0 && rooted(e) => None,
                Some(e) => path(e),
            };
            let itself = matches!(select, Some(Expr::ContextItem));
            let items = match (&p, select) {
                (None, Some(e)) if !itself => Some(value(e, false, at, cur, cx)?),
                _ => None,
            };
            let mode = match mode {
                ModeRef::Named(m) => *m,
                ModeRef::Current => d.xsl.mode.get(),
            };
            let (ps, tunnel) = exec::with_params(params, cx)?;
            if let Some(items) = items {
                return exec::apply(mode, items, &ps, tunnel, cx, out);
            }
            match p {
                None => rule(mode, 0, None, &ps, tunnel, at, cur, &cx.with_focus(Focus { item: cx.focus.item.clone(), position: 1, size: 1 }), out),
                Some(p) if p.rest.is_empty() && !p.deep => apply(mode, 0, &p, ps, tunnel, at, cur, cx, out),
                Some(p) => {
                    d.xsl.carried.borrow_mut().push((ps, tunnel));
                    let r = over_results(&p, at, cur, cx, out, &mut |it, n, cx, out| {
                        let (ps, tunnel) = cx.dynx().xsl.carried.borrow().last().cloned().unwrap_or_default();
                        exec::apply_one(mode, Focus { item: Some(it), position: n, size: UNKNOWN }, 0, None, &ps, tunnel, cx, out)
                    });
                    d.xsl.carried.borrow_mut().pop();
                    r
                }
            }
        }
        Instr::ApplyImports { params } | Instr::NextMatch { params } if params.iter().all(|p| still_value(&p.value)) => {
            let Some(ctx) = d.xsl.rule.borrow().clone() else {
                return Err(XdmError::new("XTDE0560", "xsl:apply-imports or xsl:next-match with no current template rule"));
            };
            let (ps, tunnel) = exec::with_params(params, cx)?;
            let (from, below) = if matches!(i, Instr::NextMatch { .. }) { (ctx.index + 1, None) } else { (0, Some(ctx.precedence)) };
            rule(ctx.mode, from, below, &ps, tunnel, at, cur, cx, out)
        }
        _ => hold(i, instr_name(i), at, cur, cx, out),
    }
}

/// xsl:copy-of of N, the skeleton of the node open at AT, as it is read: the
/// namespaces in scope on it, and on each element in it its own.
fn copy_out(n: NodeRef<'_>, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>, out: &mut Builder) -> R {
    let d = cx.dynx();
    if rt::copy_shallow(out, n, true) {
        for a in n.attributes() {
            out.attribute(a.name().expect("an attribute has a name").clone(), a.value().unwrap_or(""));
        }
    }
    let mut told = cur.taken;
    while let Some(e) = cur.next()? {
        match e {
            Event::Start(t) => {
                out.start_element(t.name.clone());
                for (p, u) in &t.namespaces {
                    out.namespace(p, u);
                }
                for (name, value, _) in &t.attributes {
                    out.attribute(name.clone(), value);
                }
            }
            Event::End => {
                out.end_element();
                if cur.open.len() < at.level {
                    break;
                }
            }
            Event::Text(t, _) => {
                out.text(&t);
            }
            Event::Comment(t, _) => {
                out.comment(&t);
            }
            Event::Pi(target, data, _) => {
                out.processing_instruction(&target, &data);
            }
        }
        if cur.taken - told > 1 << 14 {
            told = cur.taken;
            exec::part(d, out)?;
        }
    }
    Ok(())
}

/// The instruction MAKE makes of a select whose value is the text S.
fn written(s: &str, cx: &Cx<'_, '_>, out: &mut Builder, make: impl FnOnce(Option<Expr>) -> Instr) -> R {
    let i = make(Some(Expr::Const(vec![crate::plan::Frozen::Str(s.into(), xdm::value::StrType::Str)])));
    exec::instr(&i, cx, out)
}

fn instr_name(i: &Instr) -> &'static str {
    match i {
        Instr::ForEachGroup { .. } => "for-each-group",
        Instr::Map(_) | Instr::MapEntry { .. } => "map",
        Instr::Conditional(_) | Instr::WherePopulated(_) => "conditional content",
        Instr::Try { .. } => "try",
        Instr::If(..) | Instr::Choose(..) => "a consuming test",
        Instr::ForEach { .. } => "for-each",
        Instr::Attribute { .. } | Instr::Pi { .. } | Instr::Namespace { .. } => "attribute",
        Instr::AnalyzeString { .. } => "analyze-string",
        Instr::ResultDocument { .. } => "result-document",
        Instr::Number(_) => "number",
        Instr::Evaluate(_) => "evaluate",
        Instr::Copy { .. } => "copy",
        _ => "an instruction",
    }
}

fn hold(i: &Instr, what: &'static str, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>, out: &mut Builder) -> R {
    exec::instr(i, &held(what, at, cur, cx)?, out)
}

fn still_avt(a: &Avt) -> bool {
    a.0.iter().all(|p| match p {
        AvtPart::Lit(_) => true,
        AvtPart::Expr(e) | AvtPart::First(e) => still(e),
    })
}

fn still_value(v: &Value) -> bool {
    match v {
        Value::Select(e) => still(e),
        Value::Content(b, _) => b.iter().all(still_instr),
        Value::Empty => true,
    }
}

/// exec::value for a value that consumes.
fn variable<'d>(v: &Value, ty: &Option<crate::types::SeqType>, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let seq = match v {
        Value::Select(e) => {
            let atomized = ty.as_ref().is_some_and(|t| t.is_atomic());
            value(e, atomized, at, cur, cx)?
        }
        Value::Content(body, _) if ty.is_some() => collected(cx, |out| constructor(body, at, cur, cx, out))?,
        Value::Content(body, base) => {
            let mut b = Builder::new();
            b.set_temporary(true);
            b.begin_document_content();
            constructor(body, at, cur, cx, &mut b)?;
            b.end_document_content();
            b.check()?;
            if let Some(base) = base {
                b.set_base_uri(base);
            }
            vec![Item::Node(arena(cx.dynx())?.alloc(b.finish()).root_ref())]
        }
        Value::Empty => Vec::new(),
    };
    match ty {
        Some(t) => exec::as_xslt(coerce(seq, t, "a variable's value", cx.dynx()), "XTTE0570"),
        None => Ok(seq),
    }
}

/// E's items given to PUT as they come, where their trees need not outlive
/// their scope.
fn each_item(e: &Expr, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>, out: &mut Builder, put: &mut dyn FnMut(&[Item<'_>], &mut Builder)) -> R {
    let d = cx.dynx();
    let p = if out.at_sequence_top() || at.level > 0 && rooted(e) || still(e) { None } else { path(e) };
    let Some(p) = p else {
        let v = value(e, false, at, cur, cx)?;
        put(&v, out);
        return Ok(());
    };
    let prev = d.xsl.current.replace(cx.focus.item.clone());
    let r = each_result(&p, at.level, cur, cx, &mut |v, inner| {
        put(&v, out);
        exec::part(inner.dynx(), out)?;
        Ok(true)
    });
    *d.xsl.current.borrow_mut() = prev;
    r
}

/// What is done with each node of a loop.
enum Looping<'b> {
    /// A body in the focus of each, which may stream in its turn.
    Each(&'b [Instr]),
    /// xsl:copy of the one node selected: its body, whether its namespaces go
    /// with it, the attribute sets it uses.
    Copy(&'b [Instr], super::ir::CopyNs, &'b [String]),
    /// The best rule of a mode, its parameters the last State::carried; and
    /// how many items are before the first (a built-in rule's are the
    /// attributes and the children, one sequence: XSLT 3.0 §6.7).
    Apply(usize, usize),
}

struct Loop<'l, 'b, 'o> {
    what: &'l mut Looping<'b>,
    out: &'o mut Builder,
}

impl Loop<'_, '_, '_> {
    /// The node open at LEVEL, below [`DEEPEST`]: whole, and the ordinary
    /// evaluator's.
    fn deep(&mut self, level: usize, n: usize, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<bool> {
        note(cx, "nesting", At { level });
        let node = cur.whole(level, arena(cx.dynx())?)?;
        let focus = Focus { item: Some(Item::Node(node)), position: n, size: UNKNOWN };
        match self.what {
            Looping::Each(body) => exec::run(body, &cx.with_focus(focus), self.out)?,
            Looping::Copy(body, namespaces, sets) => {
                exec::start_copy(self.out, node, *namespaces);
                let cx = cx.with_focus(focus);
                exec::apply_sets(sets, &cx, self.out, 0)?;
                exec::run(body, &cx, self.out)?;
                self.out.end_element();
            }
            Looping::Apply(mode, before) => {
                let (params, tunnel) = cx.dynx().xsl.carried.borrow().last().cloned().unwrap_or_default();
                exec::apply_one(*mode, Focus { position: n + *before, ..focus }, 0, None, &params, tunnel, cx, self.out)?;
            }
        }
        exec::part(cx.dynx(), self.out)?;
        Ok(true)
    }
}

impl EachNode for Loop<'_, '_, '_> {
    fn node(&mut self, found: Found, n: usize, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<bool> {
        let a = arena(cx.dynx())?;
        if let Found::Element(level) = found {
            if level > DEEPEST {
                return self.deep(level, n, cur, cx);
            }
        }
        let more = match self.what {
            Looping::Each(body) => {
                match found {
                    Found::Element(level) => {
                        let node = cur.skeleton(level, a)?;
                        constructor(body, At { level }, cur, &cx.with_focus(Focus { item: Some(Item::Node(node)), position: n, size: UNKNOWN }), self.out)?;
                    }
                    Found::Leaf(e) => {
                        let node = cur.leaf(&e, a)?;
                        exec::run(body, &cx.with_focus(Focus { item: Some(Item::Node(node)), position: n, size: UNKNOWN }), self.out)?;
                    }
                }
                true
            }
            Looping::Copy(body, namespaces, sets) => {
                if n > 1 {
                    return Err(XdmError::new("XTTE3180", "xsl:copy select gives more than one item"));
                }
                match found {
                    Found::Element(level) => {
                        let node = cur.skeleton(level, a)?;
                        let cx = cx.with_focus(Focus { item: Some(Item::Node(node)), position: 1, size: 1 });
                        exec::start_copy(self.out, node, *namespaces);
                        exec::apply_sets(sets, &cx, self.out, 0)?;
                        constructor(body, At { level }, cur, &cx, self.out)?;
                        self.out.end_element();
                    }
                    Found::Leaf(e) => rt::copy_node(self.out, cur.leaf(&e, a)?),
                }
                // a second one is an error, so the rest is looked at
                return Ok(true);
            }
            Looping::Apply(mode, before) => {
                let n = n + *before;
                let (params, tunnel) = cx.dynx().xsl.carried.borrow().last().cloned().unwrap_or_default();
                match found {
                    Found::Element(level) => {
                        let node = cur.skeleton(level, a)?;
                        rule(*mode, 0, None, &params, tunnel, At { level }, cur, &cx.with_focus(Focus { item: Some(Item::Node(node)), position: n, size: UNKNOWN }), self.out)?;
                    }
                    Found::Leaf(e) => {
                        let node = cur.leaf(&e, a)?;
                        exec::apply_one(*mode, Focus { item: Some(Item::Node(node)), position: n, size: UNKNOWN }, 0, None, &params, tunnel, cx, self.out)?;
                    }
                }
                true
            }
        };
        exec::part(cx.dynx(), self.out)?;
        Ok(more)
    }
}

/// A loop writing to OUT; at a sequence's top level, whose items are kept,
/// with the nodes' trees kept too.
fn loop_over(p: &Path, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>, out: &mut Builder, what: &mut Looping<'_>) -> R {
    if !out.at_sequence_top() {
        return each(p, at.level, cur, cx, &mut Loop { what, out });
    }
    let d = cx.dynx();
    let mut all: Vec<Item<'_>> = Vec::new();
    struct Kept<'l, 'b, 'k, 'd, 'x> {
        what: &'l mut Looping<'b>,
        all: &'k mut Vec<Item<'d>>,
        d: &'x Dyn<'d>,
        temporary: bool,
    }
    impl EachNode for Kept<'_, '_, '_, '_, '_> {
        fn node(&mut self, found: Found, n: usize, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<bool> {
            let mut b = Builder::new();
            b.set_sequence_mode(true);
            b.set_temporary(self.temporary);
            let more = Loop { what: self.what, out: &mut b }.node(found, n, cur, cx)?;
            let a = arena(cx.dynx())?;
            let items = b.finish_items(a, None)?;
            self.all.extend(leave(&items, a, self.d)?);
            Ok(more)
        }
    }
    each(p, at.level, cur, cx, &mut Kept { what, all: &mut all, d, temporary: out.is_temporary() })?;
    push_items(out, &all);
    Ok(())
}

/// BODY over each result of P, and its place.
#[allow(clippy::type_complexity)]
fn over_results(p: &Path, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>, out: &mut Builder, body: &mut dyn for<'s> FnMut(Item<'s>, usize, &Cx<'_, 's>, &mut Builder) -> R) -> R {
    let d = cx.dynx();
    let (top, temporary) = (out.at_sequence_top(), out.is_temporary());
    let mut all: Vec<Item<'_>> = Vec::new();
    let mut n = 0;
    each_result(p, at.level, cur, cx, &mut |v, cx| {
        for it in v {
            n += 1;
            if top {
                // the items are kept, and so are their trees
                let items = exec::collect(temporary, cx, &mut |b| body(it.clone(), n, cx, b))?;
                all.extend(leave(&items, arena(cx.dynx())?, d)?);
            } else {
                body(it, n, cx, out)?;
            }
        }
        if top { Ok(true) } else { exec::part(cx.dynx(), out).map(|()| true) }
    })?;
    push_items(out, &all);
    Ok(())
}

/// What a running xsl:for-each-group has of the group being read.
struct Grouping<'g, 'o> {
    by: &'g GroupBy,
    composite: bool,
    body: &'g [Instr],
    stages: Stages<'g>,
    /// The items read, their place, and the groups done.
    items: usize,
    groups: usize,
    /// The group's items, and its key, in the arena made for it.
    open: Option<(Rc<TreeArena>, Vec<(Rc<Document>, usize)>, Vec<AtomicValue>, Vec<AtomicValue>)>,
    ended: bool,
    out: &'o mut Builder,
}

impl Grouping<'_, '_> {
    /// The group read run: its nodes are in no scope's arena but its own.
    fn close(&mut self, cx: &Cx<'_, '_>) -> R {
        let Some((_, nodes, values, key)) = self.open.take() else { return Ok(()) };
        self.groups += 1;
        let arena = TreeArena::new();
        let n = self.groups;
        scoped(cx, &arena, |cx| {
            let mut items: Seq<'_> = values.into_iter().map(Item::Atomic).collect();
            for (doc, at) in nodes {
                let home = arena.find(Rc::as_ptr(&doc)).unwrap_or_else(|| arena.alloc(doc));
                items.push(Item::Node(home.node_ref(at)));
            }
            let d = cx.dynx();
            let first = items.first().cloned();
            *d.xsl.rule.borrow_mut() = None;
            *d.xsl.group.borrow_mut() = Some(Rc::new((key.into_iter().map(Item::Atomic).collect(), items)));
            exec::run(self.body, &cx.with_focus(Focus { item: first, position: n, size: UNKNOWN }), self.out)
        })?;
        exec::part(cx.dynx(), self.out)
    }

    fn add<'s>(&mut self, v: Seq<'s>, cx: &Cx<'_, 's>) -> R {
        let d = cx.dynx();
        let here = arena(d)?;
        for it in v {
            self.items += 1;
            let mut key = Vec::new();
            let begins = match self.by {
                GroupBy::Adjacent(e) => {
                    let k = exec::ev(e, &cx.with_focus(Focus { item: Some(it.clone()), position: self.items, size: UNKNOWN }))?;
                    let g = rt::group_adjacent(vec![it.clone()], |_| Ok(k.clone()), self.composite)?;
                    key = atoms(g.into_iter().next().map(|g| g.key).unwrap_or_default())?;
                    self.open.as_ref().is_some_and(|o| !rt::same_grouping_key(&o.3, &key))
                }
                GroupBy::StartingWith(p) => exec::matches(p, &it, d)?,
                _ => self.ended,
            };
            if begins {
                self.close(cx)?;
            }
            if let GroupBy::EndingWith(p) = self.by {
                self.ended = exec::matches(p, &it, d)?;
            }
            let open = self.open.get_or_insert_with(|| (Rc::new(TreeArena::new()), Vec::new(), Vec::new(), key));
            match &it {
                Item::Node(n) => open.1.push((here.rc(n.document()).ok_or_else(|| XdmError::new("XDMK0001", "a group's node is of no scope"))?, n.document_order())),
                Item::Atomic(a) => open.2.push(a.clone()),
                _ => return Err(XdmError::new("XDMK0001", "a group's item is neither a node nor an atomic value")),
            }
        }
        Ok(())
    }
}

impl EachNode for Grouping<'_, '_> {
    fn node(&mut self, found: Found, _: usize, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<bool> {
        let v = self.stages.of(found, cur, cx)?;
        self.add(v, cx)?;
        Ok(!self.stages.done)
    }
}

#[allow(clippy::too_many_arguments)]
fn iterate<'a, 'd>(p: &Path, params: &[(Value, Option<crate::types::SeqType>)], names: &[String], body: &[Instr], completion: &[Instr], at: At, cur: &mut Cursor<'_>, cx: &Cx<'a, 'd>, out: &mut Builder) -> R {
    struct Steps<'l, 'k, 'd, 'x, 'o> {
        path: &'l Path,
        stages: Stages<'l>,
        n: usize,
        params: &'l [(Value, Option<crate::types::SeqType>)],
        names: &'l [String],
        body: &'l [Instr],
        /// The frame the parameters are in, at BASE on: each scope's frame
        /// begins as it is.
        frame: &'x Frame<'x, 'd>,
        base: usize,
        out: &'o mut Builder,
        broke: &'k mut bool,
    }
    impl Steps<'_, '_, '_, '_, '_> {
        fn step<'s>(&mut self, r: R, cx: &Cx<'_, 's>) -> XdmResult<bool> {
            match r {
                Ok(()) => Ok(true),
                Err(e) if e.code == ITERATE_NEXT => {
                    for (n, v) in std::mem::take(&mut *cx.dynx().xsl.iterate_params.borrow_mut()) {
                        let j = self.names.iter().position(|x| *x == n).ok_or_else(|| XdmError::new("XTSE3130", format!("xsl:next-iteration names no parameter {n}")))?;
                        let v = match &self.params[j].1 {
                            Some(t) => exec::as_xslt(coerce(v, t, "an xsl:iterate parameter", cx.dynx()), "XTTE0590")?,
                            None => v,
                        };
                        let kept = leave(&v, arena(cx.dynx())?, self.frame.dynx)?;
                        self.frame.locals.borrow_mut()[self.base + j] = kept;
                        cx.frame.locals.borrow_mut()[self.base + j] = v;
                    }
                    Ok(true)
                }
                Err(e) if e.code == ITERATE_BREAK => {
                    *self.broke = true;
                    Ok(false)
                }
                Err(e) => Err(e),
            }
        }
    }
    impl EachNode for Steps<'_, '_, '_, '_, '_> {
        fn node(&mut self, found: Found, n: usize, cur: &mut Cursor<'_>, cx: &Cx<'_, '_>) -> XdmResult<bool> {
            let a = arena(cx.dynx())?;
            let more = match found {
                Found::Element(level) if self.path.rest.is_empty() && !self.path.deep => {
                    let node = cur.skeleton(level, a)?;
                    let cx = cx.with_focus(Focus { item: Some(Item::Node(node)), position: n, size: UNKNOWN });
                    let r = constructor(self.body, At { level }, cur, &cx, self.out);
                    self.step(r, &cx)?
                }
                found => {
                    let mut more = true;
                    for it in self.stages.of(found, cur, cx)? {
                        self.n += 1;
                        let cx = cx.with_focus(Focus { item: Some(it), position: self.n, size: UNKNOWN });
                        let r = exec::run(self.body, &cx, self.out);
                        more = self.step(r, &cx)?;
                        if !more {
                            break;
                        }
                    }
                    more && !self.stages.done
                }
            };
            exec::part(cx.dynx(), self.out)?;
            Ok(more)
        }
    }
    let base = cx.frame.locals.borrow().len();
    let r = (|| {
        for (v, ty) in params {
            let val = exec::value(v, ty, cx).map_err(|e| exec::iterate_mandatory(e, v))?;
            cx.frame.locals.borrow_mut().push(val);
        }
        let mut broke = false;
        each(p, at.level, cur, cx, &mut Steps { path: p, stages: Stages::new(p, cur), n: 0, params, names, body, frame: cx.frame, base, out, broke: &mut broke })?;
        if broke { Ok(()) } else { exec::run(completion, &cx.with_focus(Focus::absent()), out) }
    })();
    cx.frame.locals.borrow_mut().truncate(base);
    r
}

// ---------------------------------------------------------------------
// template rules

#[allow(clippy::too_many_arguments)]
fn apply<'d>(mode: usize, before: usize, p: &Path, params: Vec<(String, Seq<'d>)>, tunnel: Rc<Vec<(String, Seq<'d>)>>, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    let carried = &cx.dynx().xsl.carried;
    carried.borrow_mut().push((params, tunnel));
    let r = loop_over(p, at, cur, cx, out, &mut Looping::Apply(mode, before));
    carried.borrow_mut().pop();
    r
}

/// exec::apply_one for the node open at AT, CX's item its skeleton.
#[allow(clippy::too_many_arguments)]
fn rule<'d>(mode: usize, from: usize, below: Option<usize>, params: &[(String, Seq<'d>)], tunnel: Rc<Vec<(String, Seq<'d>)>>, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    let d = cx.dynx();
    let s = exec::sheet(d)?;
    let item = cx.focus.context_item()?.clone();
    let m = &s.modes[mode];
    if let Some(idx) = exec::best_rule(m, &item, from, below, d)? {
        let r = &m.rules[idx];
        let prev_rule = d.xsl.rule.replace(Some(RuleCtx { mode, index: idx, precedence: r.precedence, item: item.clone() }));
        let prev_mode = d.xsl.mode.replace(mode);
        let res = invoke(r.template, params, tunnel, at, cur, cx, out);
        *d.xsl.rule.borrow_mut() = prev_rule;
        d.xsl.mode.set(prev_mode);
        return res;
    }
    let Item::Node(n) = item else { unreachable!("a streamed node") };
    let _level = d.descend(|| "the built-in template rule".to_string())?;
    let prev_mode = d.xsl.mode.replace(mode);
    let all = || Path { steps: vec![(NodeTest::Kind(KindT::AnyNode), Vec::new())], deep: false, rest: Vec::new() };
    let element = n.kind() == NodeKind::Element;
    let r = (|| match m.on_no_match {
        OnNoMatch::Fail => Err(XdmError::new("XTDE0555", "no template matched, and the mode says fail")),
        OnNoMatch::DeepSkip if element => Ok(()),
        OnNoMatch::DeepCopy => {
            if out.at_sequence_top() {
                let whole = cur.whole(at.level, arena(d)?)?;
                rt::copy_content_node(out, whole);
                return Ok(());
            }
            copy_out(n, at, cur, cx, out)
        }
        policy => {
            let copied = policy == OnNoMatch::ShallowCopy && element;
            if copied {
                rt::copy_shallow(out, n, true);
            }
            let mut before = 0;
            if element && matches!(policy, OnNoMatch::ShallowCopy | OnNoMatch::ShallowSkip) {
                let attributes: Seq<'d> = n.attributes().map(Item::Node).collect();
                before = attributes.len();
                exec::apply(mode, attributes, params, Rc::clone(&tunnel), cx, out)?;
            }
            apply(mode, before, &all(), params.to_vec(), Rc::clone(&tunnel), at, cur, cx, out)?;
            if copied {
                out.end_element();
            }
            Ok(())
        }
    })();
    d.xsl.mode.set(prev_mode);
    r
}

/// exec::invoke for the node open at AT.
fn invoke<'d>(t: usize, params: &[(String, Seq<'d>)], tunnel: Rc<Vec<(String, Seq<'d>)>>, at: At, cur: &mut Cursor<'_>, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    exec::invoke_with(t, cx.focus.clone(), params, tunnel, cx, out, &mut |body, inner, out| constructor(body, at, cur, inner, out))
}

// ---------------------------------------------------------------------
// the doors

/// Why this evaluation reads no stream, if it does not.
pub fn refuses(sheet: &Stylesheet, d: &Dyn<'_>) -> Option<&'static str> {
    if !sheet.accumulators.is_empty() {
        return Some("accumulators"); // a tree's, kept by the kernel's walk
    }
    if d.meter.armed() {
        return Some("a quota"); // read by the one context that holds it
    }
    if !d.package_states.borrow().is_empty() {
        return Some("a loaded package");
    }
    None
}

/// xsl:source-document streamable="yes": BODY with the document of INPUT its
/// context node.
pub fn source_document(input: Box<dyn Read>, uri: &str, body: &[Instr], cx: &Cx<'_, '_>, out: &mut Builder) -> R {
    let d = cx.dynx();
    let mut cur = Cursor::new(input, uri, &*exec::sheet(d)?, d.docs);
    d.xsl.streamed.borrow_mut().documents += 1;
    let node = cur.document(arena(d)?)?;
    constructor(body, At { level: 0 }, &mut cur, &cx.with_focus(Focus::of_node(node)), out)?;
    // a document is well-formed to its end, whatever of it was asked for
    cur.finish(0)
}

/// The initial mode applied to the document of INPUT.
pub fn principal<'d>(mode: usize, input: Box<dyn Read>, uri: &str, params: &[(String, Seq<'d>)], tunnel: Rc<Vec<(String, Seq<'d>)>>, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    let d = cx.dynx();
    let mut cur = Cursor::new(input, uri, &*exec::sheet(d)?, d.docs);
    d.xsl.streamed.borrow_mut().documents += 1;
    let node = cur.document(arena(d)?)?;
    rule(mode, 0, None, params, tunnel, At { level: 0 }, &mut cur, &cx.with_focus(Focus::of_node(node)), out)?;
    cur.finish(0)
}
