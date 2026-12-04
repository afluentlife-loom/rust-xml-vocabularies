//! Patterns (XSLT 3.0 §5.5).
//!
//! THE GRAMMAR. §5.5.2's Pattern30 is seventeen productions, each a
//! restricted form of an XPath 3.0 one ("Constructs whose names are
//! suffixed with P are restricted forms of the corresponding XPath 3.0
//! construct"), so a pattern is read by the generated parser in XPath mode
//! and compiled by the plan's compiler, and the restrictions are checked
//! on the compiled form ([`Pattern::of`]): forward axes only
//! (ForwardAxisP), a rooted path's head a variable or one of doc, id,
//! element-with-id, key, root (OuterFunctionName), no operator outside
//! union / intersect / except. Anything else is XTSE0340. (The productions
//! as data, generated as the XQuery grammar is, would need a CL-side
//! emitter for the XSLT spec's EBNF: plan-0039's QUESTIONS.)
//!
//! THE MEANING (§5.5.3). A predicate pattern matches an item whose
//! singleton focus satisfies its predicates. A selection pattern matches a
//! node N when `root(.)//(EE)' contains N: matched here BACKWARDS from N,
//! step by step through the parent (or ancestors, for `//' and the
//! descendant axes), a step's predicates evaluated from the candidate
//! context so positions count as the equivalent expression counts them;
//! the first step is child-or-top / attribute-or-top (a parentless node
//! matches it), and a document-node() test on it the self axis. A shape
//! the backward match does not model (a parenthesized union with
//! predicates) is evaluated as the equivalent expression itself.

use crate::ctx::{Cx, Frame};
use crate::plan::{CompileError, Expr, NameT, NodeTest};
use crate::types::{KindName, KindT};
use xdm::rt::{self, Axis, Focus, Item};
use xdm::{NodeKind, NodeRef, XdmError, XdmResult};

#[derive(Debug)]
pub enum Pattern {
    /// `.` and its predicates.
    Predicate(Vec<Expr>),
    Path(PathPat),
    Union(Vec<Pattern>),
    Intersect(Box<Pattern>, Box<Pattern>),
    Except(Box<Pattern>, Box<Pattern>),
    /// §5.5.3's equivalent expression, evaluated.
    Generic(Equivalent),
}

/// An equivalent expression, as [`generic`] evaluates it.
#[derive(Debug)]
pub struct Equivalent {
    /// From a node that has a parent, or a document node.
    below: Expr,
    /// From a parentless node of another kind: the or-top axes select it.
    top: Expr,
    /// The filing and default priority of an intersect's or an except's
    /// first operand, which are the whole's (XSLT 3.0 §6.5).
    first: Option<(Filing, f64)>,
}

impl Equivalent {
    fn new(e: Expr, first: Option<(Filing, f64)>) -> Self {
        Equivalent { below: leading(e.clone(), false), top: leading(e, true), first }
    }
}

/// E with the axis of each leading step of it adjusted (XSLT 3.0 §5.5.3):
/// document-node() on the self axis, and from a parentless node (TOP) the
/// child-or-top, attribute-or-top and namespace-or-top axes: that node if it
/// is of the axis's kind, and what the axis selects. (The definition's own
/// words have the node alone, and would let `p' match no child of a
/// parentless element; the section's statement that it matches any is kept.)
fn leading(e: Expr, top: bool) -> Expr {
    let both = |a: Box<Expr>, b: Box<Expr>| (Box::new(leading(*a, top)), Box::new(leading(*b, top)));
    match e {
        Expr::Step { axis: Axis::Child, test: test @ NodeTest::Kind(KindT::Document(_)), preds } => Expr::Step { axis: Axis::SelfAxis, test, preds },
        Expr::Step { axis, test, preds } if top && matches!(axis, Axis::Child | Axis::Attribute | Axis::Namespace) => {
            let below = Expr::Step { axis, test: test.clone(), preds: preds.clone() };
            let (kind, named) = match (axis, test) {
                (Axis::Attribute, NodeTest::Name(NameT::Q(u, l))) => (KindT::Attribute(Some(KindName::Q(u, l))), None),
                (Axis::Attribute, NodeTest::Name(NameT::Local(l))) => (KindT::Attribute(Some(KindName::Local(l))), None),
                (Axis::Attribute, NodeTest::Name(NameT::Any) | NodeTest::Kind(KindT::AnyNode)) => (KindT::Attribute(None), None),
                (Axis::Namespace, NodeTest::Name(NameT::Any) | NodeTest::Kind(KindT::AnyNode)) => (KindT::Namespace, None),
                (_, NodeTest::Kind(k)) => (k, None),
                (_, t) => (KindT::AnyNode, Some(t)),
            };
            let test = named.unwrap_or(NodeTest::Kind(kind));
            Expr::Union(Box::new(Expr::Step { axis: Axis::SelfAxis, test, preds }), Box::new(below))
        }
        Expr::Path(mut steps) if !steps.is_empty() => {
            let first = leading(steps.remove(0), top);
            steps.insert(0, first);
            Expr::Path(steps)
        }
        Expr::Filter(inner, preds) if !is_head(&inner) => Expr::Filter(Box::new(leading(*inner, top)), preds),
        Expr::Union(a, b) => {
            let (a, b) = both(a, b);
            Expr::Union(a, b)
        }
        Expr::Intersect(a, b) => {
            let (a, b) = both(a, b);
            Expr::Intersect(a, b)
        }
        Expr::Except(a, b) => {
            let (a, b) = both(a, b);
            Expr::Except(a, b)
        }
        e => e,
    }
}

#[derive(Debug)]
pub enum Start {
    /// A RelativePathExprP: any context.
    Relative,
    /// `/…': the context of the first step is a document node.
    Root,
    /// A RootedPath's head (a variable, or a call of doc, id, key …): the
    /// first step's context is one of its nodes.
    Head(Expr),
}

/// The technique: spec:doc-rust-template-rules#pattern-backwards (implements) “A pattern is matched from the node upwards”.
#[derive(Debug)]
pub struct PathPat {
    pub start: Start,
    pub steps: Vec<PStep>,
}

#[derive(Debug)]
pub struct PStep {
    pub axis: Axis,
    pub test: NodeTest,
    pub preds: Vec<Expr>,
    /// The step's own number, unique in the process: the key of its
    /// siblings' positions (State::positions, cl plan-0630).
    pub id: u64,
}

static NEXT_STEP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What one alternative can match, read from its last step (cl plan-0645):
/// the template-rule index's filing (super::ir::RuleIndex). Every node the
/// alternative matches is of what its filing names — a superset, the
/// pattern still matched whole — so a rule filed elsewhere is never asked.
#[derive(Clone, Debug, PartialEq)]
pub enum Filing {
    /// Any item: a predicate pattern, a variable's or a function's nodes,
    /// a shape the last step does not decide.
    Any,
    /// Nodes of these kinds ([`kind_bit`]'s bits), whatever their names.
    Kinds(u8),
    /// Elements of this local name (the namespace left to the pattern).
    Element(String),
    /// Attributes of this local name.
    Attribute(String),
    /// Processing instructions of this target.
    Pi(String),
}

/// NodeKind's bit in a [`Filing::Kinds`] set.
pub fn kind_bit(k: NodeKind) -> u8 {
    1 << kind_slot(k)
}

/// NodeKind's place among the index's kind lists.
pub fn kind_slot(k: NodeKind) -> usize {
    match k {
        NodeKind::Document => 0,
        NodeKind::Element => 1,
        NodeKind::Attribute => 2,
        NodeKind::Text => 3,
        NodeKind::Comment => 4,
        NodeKind::ProcessingInstruction => 5,
        NodeKind::Namespace => 6,
    }
}

fn bad(what: &str) -> CompileError {
    CompileError::Static(XdmError::new("XTSE0340", format!("not a pattern: {what}")))
}

fn forward(axis: Axis) -> bool {
    matches!(axis, Axis::Child | Axis::Descendant | Axis::Attribute | Axis::SelfAxis | Axis::DescendantOrSelf | Axis::Namespace)
}

/// Is E a RootedPath's head: a variable reference, or one of the calls
/// OuterFunctionName allows (with any predicates)?
fn is_head(e: &Expr) -> bool {
    match e {
        Expr::Local(_) | Expr::Global(_) | Expr::Captured(_) => true,
        Expr::Call(b, _) => matches!(crate::funcs::id_name(b.id), Some((crate::plan::FN_NS, "doc" | "id" | "element-with-id" | "root"))),
        Expr::Ext(x) => x.kind() == "key",
        Expr::Filter(inner, _) => is_head(inner),
        _ => false,
    }
}

impl Pattern {
    /// The pattern a compiled expression is, or XTSE0340.
    pub fn of(e: Expr) -> Result<Pattern, CompileError> {
        Ok(match e {
            Expr::Union(a, b) => {
                let mut alts = Vec::new();
                for x in [*a, *b] {
                    match Pattern::of(x)? {
                        Pattern::Union(v) => alts.extend(v),
                        p => alts.push(p),
                    }
                }
                Pattern::Union(alts)
            }
            // both operands are evaluated from one context: they are matched
            // apart only where that says the same
            Expr::Intersect(a, b) => {
                let (p, q) = (Pattern::of((*a).clone())?, Pattern::of((*b).clone())?);
                match (p.reach(), q.reach()) {
                    (Some(x), Some(y)) if x == y || x == 0 || y == 0 => Pattern::Intersect(Box::new(p), Box::new(q)),
                    _ => Pattern::Generic(Equivalent::new(Expr::Intersect(a, b), Some((p.filing(), p.default_priority())))),
                }
            }
            Expr::Except(a, b) => {
                let (p, q) = (Pattern::of((*a).clone())?, Pattern::of((*b).clone())?);
                match (p.reach(), q.reach()) {
                    (Some(x), Some(y)) if x == y || y == 0 => Pattern::Except(Box::new(p), Box::new(q)),
                    _ => Pattern::Generic(Equivalent::new(Expr::Except(a, b), Some((p.filing(), p.default_priority())))),
                }
            }
            Expr::ContextItem => Pattern::Predicate(Vec::new()),
            Expr::Filter(inner, preds) if matches!(*inner, Expr::ContextItem) => Pattern::Predicate(preds),
            Expr::Root => Pattern::Path(PathPat { start: Start::Root, steps: Vec::new() }),
            Expr::Step { .. } => Self::path(vec![e])?,
            Expr::Path(steps) => Self::path(steps)?,
            e if is_head(&e) => Pattern::Path(PathPat { start: Start::Head(e), steps: Vec::new() }),
            // a parenthesized pattern with predicates: (a|b)[1]
            Expr::Filter(inner, preds) => {
                Pattern::of(*inner.clone())?;
                Pattern::Generic(Equivalent::new(Expr::Filter(inner, preds), None))
            }
            other => return Err(bad(&format!("{other:?}").chars().take(60).collect::<String>())),
        })
    }

    fn path(steps: Vec<Expr>) -> Result<Pattern, CompileError> {
        let mut it = steps.into_iter().peekable();
        let start = match it.peek() {
            Some(Expr::Root) => {
                it.next();
                Start::Root
            }
            Some(e) if is_head(e) => Start::Head(it.next().expect("peeked")),
            _ => Start::Relative,
        };
        let rest: Vec<Expr> = it.collect();
        let mut out = Vec::with_capacity(rest.len());
        let mut generic = false;
        for s in &rest {
            match s {
                Expr::Step { axis, test, preds } => {
                    if !forward(*axis) {
                        return Err(bad("a reverse axis"));
                    }
                    let id = NEXT_STEP.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    out.push(PStep { axis: *axis, test: test.clone(), preds: preds.clone(), id });
                }
                // a parenthesized union as a step: matched as the expression
                Expr::Filter(..) | Expr::Union(..) | Expr::Intersect(..) | Expr::Except(..) => generic = true,
                other => return Err(bad(&format!("{other:?}").chars().take(60).collect::<String>())),
            }
        }
        if generic {
            let mut all = Vec::new();
            match start {
                Start::Root => all.push(Expr::Root),
                Start::Head(h) => all.push(h),
                Start::Relative => {}
            }
            all.extend(rest);
            return Ok(Pattern::Generic(Equivalent::new(Expr::Path(all), None)));
        }
        Ok(Pattern::Path(PathPat { start, steps: out }))
    }

    /// How many levels above a node it matches its one context is: 0 where
    /// the context does not matter (a rooted pattern), None where there may
    /// be several. A first step that a parentless node matches is one level
    /// all the same: two patterns of one reach have their contexts together.
    fn reach(&self) -> Option<usize> {
        match self {
            Pattern::Path(PathPat { start: Start::Relative, steps }) => steps.iter().try_fold(0, |n, s| match (s.axis, &s.test) {
                (Axis::Child, NodeTest::Kind(KindT::Document(_))) | (Axis::SelfAxis, _) => None,
                (Axis::Child | Axis::Attribute | Axis::Namespace, _) => Some(n + 1),
                _ => None,
            }),
            Pattern::Path(_) => Some(0),
            Pattern::Intersect(a, b) | Pattern::Except(a, b) => (a.reach()? == b.reach()?).then(|| a.reach())?,
            Pattern::Union(v) => {
                let first = v.first()?.reach()?;
                v.iter().all(|p| p.reach() == Some(first)).then_some(first)
            }
            Pattern::Predicate(_) | Pattern::Generic(_) => None,
        }
    }

    /// The alternatives a template rule's pattern is split into (§6.5),
    /// outer parentheses stripped.
    pub fn alternatives(self) -> Vec<Pattern> {
        match self {
            Pattern::Union(v) => v,
            p => vec![p],
        }
    }

    /// The highest default priority of the alternatives (an accumulator
    /// rule's pattern is not split).
    pub fn alternatives_priority(&self) -> f64 {
        match self {
            Pattern::Union(v) => v.iter().map(Pattern::default_priority).fold(f64::MIN, f64::max),
            p => p.default_priority(),
        }
    }

    /// §6.5's default priority of one alternative.
    pub fn default_priority(&self) -> f64 {
        fn kind_priority(k: &KindT) -> f64 {
            match k {
                KindT::Element(Some(_)) | KindT::Attribute(Some(_)) => 0.0,
                KindT::Pi(Some(_)) => 0.0,
                KindT::Document(Some(e)) => kind_priority(e),
                _ => -0.5,
            }
        }
        match self {
            Pattern::Predicate(p) => {
                if p.is_empty() {
                    -1.0
                } else {
                    1.0
                }
            }
            Pattern::Intersect(a, _) | Pattern::Except(a, _) => a.default_priority(),
            Pattern::Generic(Equivalent { first: Some((_, p)), .. }) => *p,
            Pattern::Path(PathPat { start: Start::Root, steps }) if steps.is_empty() => -0.5,
            Pattern::Path(PathPat { start: Start::Relative, steps }) if steps.len() == 1 && steps[0].preds.is_empty() => match &steps[0].test {
                NodeTest::Name(NameT::Q(..) | NameT::Local(_)) => 0.0,
                NodeTest::Name(NameT::Ns(_) | NameT::LocalAny(_)) => -0.25,
                NodeTest::Name(NameT::Any) => -0.5,
                NodeTest::Kind(k) => kind_priority(k),
                // a dynamic node test's evaluated keys, which no pattern
                // holds (cl plan-0360)
                NodeTest::Keys(_) => 0.5,
            },
            _ => 0.5,
        }
    }

    /// What this alternative can match (cl plan-0645): an intersection or
    /// a difference what its first operand can; a path what its last step's
    /// test admits on its axis, as PathPat::match_to tests it; anything
    /// else any item.
    pub fn filing(&self) -> Filing {
        match self {
            Pattern::Intersect(a, _) | Pattern::Except(a, _) => a.filing(),
            Pattern::Path(p) => p.filing(),
            Pattern::Generic(Equivalent { first: Some((f, _)), .. }) => f.clone(),
            Pattern::Predicate(_) | Pattern::Union(_) | Pattern::Generic(_) => Filing::Any,
        }
    }

    /// Does ITEM match? CX is the matching context: the frame of no
    /// template (a pattern sees the global variables only), its dynamic
    /// state's current() set to ITEM by the caller.
    pub fn matches<'d>(&self, item: &Item<'d>, cx: &Cx<'_, 'd>) -> XdmResult<bool> {
        match self {
            Pattern::Predicate(preds) => {
                let focus = Focus { item: Some(item.clone()), position: 1, size: 1 };
                let inner = cx.with_focus(focus);
                for p in preds {
                    let v = crate::funcs::prim(p.eval(&inner)?);
                    if !rt::predicate_holds(&v, &inner.focus)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Pattern::Union(v) => {
                for p in v {
                    if p.matches(item, cx)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Pattern::Intersect(a, b) => Ok(a.matches(item, cx)? && b.matches(item, cx)?),
            Pattern::Except(a, b) => Ok(a.matches(item, cx)? && !b.matches(item, cx)?),
            Pattern::Path(p) => match item {
                Item::Node(n) => p.matches(*n, cx),
                _ => Ok(false),
            },
            Pattern::Generic(e) => match item {
                Item::Node(n) => generic(e, *n, cx),
                _ => Ok(false),
            },
        }
    }
}

/// `root(.)//(EE)' contains N: EE evaluated from the root and each of its
/// descendants.
fn generic<'d>(e: &Equivalent, n: NodeRef<'d>, cx: &Cx<'_, 'd>) -> XdmResult<bool> {
    let mut root = n;
    while let Some(p) = root.parent() {
        root = p;
    }
    let top = if root.kind() == NodeKind::Document { &e.below } else { &e.top };
    for (c, e) in std::iter::once((root, top)).chain(root.descendants().into_iter().map(|c| (c, &e.below))) {
        let v = e.eval(&cx.with_focus(Focus::of_node(c)))?;
        if v.iter().any(|i| i.as_node().is_some_and(|m| m.is_same(&n))) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Where PREDS's one predicate that may be positional is, when the
/// siblings' positions can be counted once a parent: the predicates after
/// it none positional (they hold in a node's own focus), those before it
/// none reading the dynamic context beyond the focus (current() among it:
/// their result for a sibling is then the same for every candidate), and
/// not a constant integer first (the step's walk stops at its node,
/// eval.rs's step_from). None: the step is evaluated from the parent.
fn positional_at(preds: &[Expr]) -> Option<usize> {
    let j = preds.iter().position(Expr::may_be_positional)?;
    if preds[j + 1..].iter().any(Expr::may_be_positional) || preds[..j].iter().any(Expr::uses_dynamic) {
        return None;
    }
    if j == 0 && matches!(&preds[0], Expr::Const(c) if matches!(c.as_slice(), [crate::plan::Frozen::Integer(_)])) {
        return None;
    }
    Some(j)
}

/// Do PREDS hold for N in its own focus (position 1, size 1)?
fn hold_alone<'d>(preds: &[Expr], n: NodeRef<'d>, cx: &Cx<'_, 'd>) -> XdmResult<bool> {
    let inner = cx.with_focus(Focus { item: Some(Item::Node(n)), position: 1, size: 1 });
    for p in preds {
        if !crate::eval::predicate_in(p, &inner)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Does the child step S, its predicate J the positional one, select N
/// from its parent P? The children of P that S's test and the predicates
/// before J keep, by document order, are counted once for P and kept in the
/// transform's State::positions; N's place among them is its position,
/// their number the size, predicate J evaluated in that focus and the later
/// ones in N's own.
///
/// The technique: spec:doc-rust-template-rules#sibling-positions (implements) “Positions are counted once for each parent”.
fn siblings_select<'d>(s: &PStep, j: usize, n: NodeRef<'d>, p: NodeRef<'d>, cx: &Cx<'_, 'd>) -> XdmResult<bool> {
    let key = (s.id, p.order_key());
    let known = cx.dynx().xsl.positions.borrow().get(&key).cloned();
    let kept = match known {
        Some(v) => v,
        None => {
            let mut v = Vec::new();
            for c in p.children() {
                if s.test.matches(Axis::Child, c) && hold_alone(&s.preds[..j], c, cx)? {
                    v.push(c.document_order());
                }
            }
            let v = std::rc::Rc::new(v);
            cx.dynx().xsl.positions.borrow_mut().insert(key, std::rc::Rc::clone(&v));
            v
        }
    };
    let at = n.document_order();
    let Some(i) = kept.binary_search(&at).ok().or_else(|| kept.iter().position(|&o| o == at)) else { return Ok(false) };
    let inner = cx.with_focus(Focus { item: Some(Item::Node(n)), position: i + 1, size: kept.len() });
    Ok(crate::eval::predicate_in(&s.preds[j], &inner)? && hold_alone(&s.preds[j + 1..], n, cx)?)
}

/// The contexts a step is tried from: one node, or a vector of them.
enum Contexts<'d> {
    One(std::iter::Once<NodeRef<'d>>),
    Many(std::vec::IntoIter<NodeRef<'d>>),
}

fn either_one(c: NodeRef<'_>) -> Contexts<'_> {
    Contexts::One(std::iter::once(c))
}

fn either_many(v: Vec<NodeRef<'_>>) -> Contexts<'_> {
    Contexts::Many(v.into_iter())
}

impl<'d> Iterator for Contexts<'d> {
    type Item = NodeRef<'d>;
    fn next(&mut self) -> Option<NodeRef<'d>> {
        match self {
            Contexts::One(i) => i.next(),
            Contexts::Many(i) => i.next(),
        }
    }
}

fn ancestors_or_self(n: NodeRef<'_>) -> Vec<NodeRef<'_>> {
    let mut out = vec![n];
    let mut c = n;
    while let Some(p) = c.parent() {
        out.push(p);
        c = p;
    }
    out
}

impl PathPat {
    /// The last step's filing: a name test its axis's principal kind of
    /// that local name (XPath 3.1 §3.3.2.1), a kind test its kind (a named
    /// element, attribute or processing instruction test its name) — node()
    /// on the child axis an element, text, comment or processing
    /// instruction, as match_to admits there — and document-node() on the
    /// self axis; `/' a document node; a rooted path's head alone any item.
    fn filing(&self) -> Filing {
        let Some(s) = self.steps.last() else {
            return match self.start {
                Start::Root => Filing::Kinds(kind_bit(NodeKind::Document)),
                _ => Filing::Any,
            };
        };
        let axis = match (&s.test, s.axis) {
            (NodeTest::Kind(KindT::Document(_)), Axis::Child) => Axis::SelfAxis,
            (_, a) => a,
        };
        let principal = match axis {
            Axis::Attribute => NodeKind::Attribute,
            Axis::Namespace => NodeKind::Namespace,
            _ => NodeKind::Element,
        };
        let named = |local: &str| match principal {
            NodeKind::Element => Filing::Element(local.to_string()),
            NodeKind::Attribute => Filing::Attribute(local.to_string()),
            k => Filing::Kinds(kind_bit(k)),
        };
        match &s.test {
            NodeTest::Name(NameT::Local(l) | NameT::Q(_, l)) => named(l),
            NodeTest::Name(_) => Filing::Kinds(kind_bit(principal)),
            NodeTest::Kind(k) => match k {
                KindT::Element(Some(KindName::Local(l) | KindName::Q(_, l))) => Filing::Element(l.clone()),
                KindT::Attribute(Some(KindName::Local(l) | KindName::Q(_, l))) => Filing::Attribute(l.clone()),
                KindT::Element(None) => Filing::Kinds(kind_bit(NodeKind::Element)),
                KindT::Attribute(None) => Filing::Kinds(kind_bit(NodeKind::Attribute)),
                KindT::Text => Filing::Kinds(kind_bit(NodeKind::Text)),
                KindT::Comment => Filing::Kinds(kind_bit(NodeKind::Comment)),
                KindT::Pi(Some(t)) => Filing::Pi(t.clone()),
                KindT::Pi(None) => Filing::Kinds(kind_bit(NodeKind::ProcessingInstruction)),
                KindT::Document(_) => Filing::Kinds(kind_bit(NodeKind::Document)),
                KindT::Namespace => Filing::Kinds(kind_bit(NodeKind::Namespace)),
                KindT::Nothing => Filing::Kinds(0),
                KindT::AnyNode => match axis {
                    Axis::Attribute => Filing::Kinds(kind_bit(NodeKind::Attribute)),
                    Axis::Namespace => Filing::Kinds(kind_bit(NodeKind::Namespace)),
                    Axis::Child => Filing::Kinds(kind_bit(NodeKind::Element) | kind_bit(NodeKind::Text) | kind_bit(NodeKind::Comment) | kind_bit(NodeKind::ProcessingInstruction)),
                    _ => Filing::Kinds(0x7f),
                },
            },
            NodeTest::Keys(_) => Filing::Any,
        }
    }

    fn matches<'d>(&self, n: NodeRef<'d>, cx: &Cx<'_, 'd>) -> XdmResult<bool> {
        self.match_to(self.steps.len(), n, cx)
    }

    /// Do the first K steps select N from a context the start allows?
    fn match_to<'d>(&self, k: usize, n: NodeRef<'d>, cx: &Cx<'_, 'd>) -> XdmResult<bool> {
        if k == 0 {
            return Ok(match &self.start {
                Start::Relative => true,
                Start::Root => n.kind() == NodeKind::Document,
                Start::Head(h) => {
                    let v = h.eval(&cx.with_focus(Focus::of_node(n)))?;
                    v.iter().any(|i| i.as_node().is_some_and(|m| m.is_same(&n)))
                }
            });
        }
        let s = &self.steps[k - 1];
        let first = k == 1 && matches!(self.start, Start::Relative);
        // `//': descendant-or-self::node() with no predicate, between steps
        if s.axis == Axis::DescendantOrSelf && s.preds.is_empty() && matches!(s.test, NodeTest::Kind(KindT::AnyNode)) && k > 1 {
            for a in ancestors_or_self(n) {
                if self.match_to(k - 1, a, cx)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        // document-node() with no explicit axis is on the self axis
        let axis = match (&s.test, s.axis) {
            (NodeTest::Kind(KindT::Document(_)), Axis::Child) => Axis::SelfAxis,
            (_, a) => a,
        };
        if !s.test.matches(axis, n) {
            return Ok(false);
        }
        // a name test on the child axis selects elements only, which
        // NodeTest::matches says; a kind test there selects no attribute,
        // namespace or document node
        if axis == Axis::Child && matches!(n.kind(), NodeKind::Attribute | NodeKind::Namespace | NodeKind::Document) {
            return Ok(false);
        }
        if axis == Axis::Attribute && n.kind() != NodeKind::Attribute || axis == Axis::Namespace && n.kind() != NodeKind::Namespace {
            return Ok(false);
        }
        // child-or-top, attribute-or-top, namespace-or-top (§5.5.3)
        let top = first && n.parent().is_none() && matches!(axis, Axis::Child | Axis::Attribute | Axis::Namespace);
        // the one context of a step on the child, attribute, namespace or
        // self axis — N's parent, or N itself — held without a vector (cl
        // plan-0645: a vector a rule tried)
        let one = match axis {
            _ if top => Some(Some(n)),
            Axis::Child | Axis::Attribute | Axis::Namespace => Some(n.parent()),
            Axis::SelfAxis => Some(Some(n)),
            _ => None,
        };
        let contexts: Vec<NodeRef<'d>> = match (one, axis) {
            (Some(_), _) => Vec::new(),
            (None, Axis::Descendant) => ancestors_or_self(n).into_iter().skip(1).collect(),
            (None, _) => ancestors_or_self(n),
        };
        // predicates none of which can read a position or a size (cl
        // plan-0600) select N from any context exactly when they hold in N's
        // own focus: the step is never evaluated over N's siblings
        let alone = top || axis == Axis::SelfAxis || !s.preds.iter().any(Expr::may_be_positional);
        // a child step with one predicate that may be positional (cl
        // plan-0630): N's position and the size among its parent's children
        // that the test and the earlier predicates keep, counted once for
        // the parent — never the step evaluated from the parent for every
        // candidate (the same positions: XSLT 3.0 §5.5.3)
        if !alone && axis == Axis::Child {
            if let (Some(p), Some(j)) = (n.parent(), positional_at(&s.preds)) {
                if !siblings_select(s, j, n, p, cx)? {
                    return Ok(false);
                }
                return self.match_to(k - 1, p, cx);
            }
        }
        let contexts = match one {
            Some(Some(c)) => either_one(c),
            Some(None) => return Ok(false),
            None => either_many(contexts),
        };
        for c in contexts {
            if !s.preds.is_empty() {
                let selected = if alone {
                    hold_alone(&s.preds, n, cx)?
                } else {
                    let step = Expr::Step { axis, test: s.test.clone(), preds: s.preds.clone() };
                    let v = step.eval(&cx.with_focus(Focus::of_node(c)))?;
                    v.iter().any(|i| i.as_node().is_some_and(|m| m.is_same(&n)))
                };
                if !selected {
                    continue;
                }
            }
            if self.match_to(k - 1, c, cx)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// A frame for matching: no locals.
pub fn match_frame<'a, 'd>(d: &'a crate::ctx::Dyn<'d>) -> Frame<'a, 'd> {
    Frame::new(d)
}

/// The name a KindName names, for messages.
pub fn kind_name(k: &KindName) -> String {
    match k {
        KindName::Local(l) => l.clone(),
        KindName::Q(ns, l) => format!("Q{{{ns}}}{l}"),
    }
}
