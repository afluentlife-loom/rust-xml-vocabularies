//! Evaluating a plan: one `match` over [`Expr`], against an arena
//! document through [`NodeRef`]s, with the focus borrowed per call.
//!
//! The XPath rules themselves are the kernel's (`xdm::rt`): comparison,
//! arithmetic, effective boolean value, the axes, the `fn:` bodies. This
//! module is the dispatcher and the glue — focus, paths, predicates,
//! folding — and does not restate them.

use crate::ctx::{self, Closure, Cx, Dyn, Frame};
use crate::funcs;
use crate::plan::{Expr, ForOver, Frozen, LookupKey, NameT, NodeTest, Over, Plan};
use crate::types::{ItemT, KindT, SeqType};
use xdm::rt::{self, Axis, Focus, Item, Seq};
use xdm::tree::NodeKind;
use xdm::{AtomicValue, NodeRef, XdmError, XdmResult};
use std::collections::HashMap;
use std::rc::Rc;

/// The atomic values the kernel grew for this evaluator, frozen: each is
/// plain data.
#[derive(Clone, Debug, PartialEq)]
pub enum FrozenExt {
    Duration(xdm::duration::DurationValue),
    DerivedInteger(i64, xdm::value::IntType),
    BigDerivedInteger(xdm::bigint::BigInt, xdm::value::IntType),
    Float(f32),
    AnyUri(Box<str>),
    HexBinary(Box<[u8]>),
    Base64Binary(Box<[u8]>),
    G(xdm::gregorian::GKind, xdm::value::DateTimeValue),
}

impl FrozenExt {
    pub fn freeze(a: &AtomicValue) -> Option<FrozenExt> {
        match a {
            AtomicValue::Duration(d) => Some(FrozenExt::Duration(*d)),
            AtomicValue::DerivedInteger(xdm::value::Int::Small(i), t) => Some(FrozenExt::DerivedInteger(*i, *t)),
            AtomicValue::DerivedInteger(xdm::value::Int::Big(b), t) => Some(FrozenExt::BigDerivedInteger((**b).clone(), *t)),
            AtomicValue::Float(x) => Some(FrozenExt::Float(*x)),
            AtomicValue::AnyUri(s) => Some(FrozenExt::AnyUri(s.as_ref().into())),
            AtomicValue::HexBinary(b) => Some(FrozenExt::HexBinary(b.as_ref().into())),
            AtomicValue::Base64Binary(b) => Some(FrozenExt::Base64Binary(b.as_ref().into())),
            AtomicValue::G(k, v) => Some(FrozenExt::G(*k, *v)),
            _ => None,
        }
    }

    pub fn thaw(&self) -> AtomicValue {
        match self {
            FrozenExt::Duration(d) => AtomicValue::Duration(*d),
            FrozenExt::DerivedInteger(i, t) => AtomicValue::DerivedInteger(xdm::value::Int::Small(*i), *t),
            FrozenExt::BigDerivedInteger(b, t) => AtomicValue::DerivedInteger(b.clone().into(), *t),
            FrozenExt::Float(x) => AtomicValue::Float(*x),
            FrozenExt::AnyUri(s) => AtomicValue::AnyUri(s.as_ref().into()),
            FrozenExt::HexBinary(b) => AtomicValue::HexBinary(b.as_ref().into()),
            FrozenExt::Base64Binary(b) => AtomicValue::Base64Binary(b.as_ref().into()),
            FrozenExt::G(k, v) => AtomicValue::G(*k, *v),
        }
    }
}

/// The item types a map or an array matches (XPath 3.1 §2.5.5.7-8): a
/// map or an array is a function too.
pub fn extra_item_matches<'d>(t: &ItemT, i: &Item<'d>, d: Option<&Dyn<'d>>) -> bool {
    match (t, i) {
        (ItemT::AnyFunction, Item::Map(_) | Item::Array(_)) => true,
        (ItemT::Map(None), Item::Map(_)) => true,
        (ItemT::Map(Some(kv)), Item::Map(m)) => {
            let (k, v) = &**kv;
            m.entries.iter().all(|(key, val)| k.matches_in(&Item::Atomic(key.clone()), d) && v.matches_in(val, d))
        }
        (ItemT::Array(None), Item::Array(_)) => true,
        (ItemT::Array(Some(t)), Item::Array(a)) => a.iter().all(|m| t.matches_in(m, d)),
        _ => false,
    }
}

impl Plan {
    /// Evaluate with CONTEXT as the context item (None: absent), in a
    /// dynamic context with nothing else in it.
    pub fn evaluate<'d>(&self, context: Option<Item<'d>>) -> XdmResult<Seq<'d>> {
        let d = Dyn::empty();
        self.evaluate_in(context, &d)
    }

    /// Evaluate with CONTEXT as the context item in the dynamic context D
    /// (its external variables, documents and closures).
    pub fn evaluate_in<'d>(&self, context: Option<Item<'d>>, d: &Dyn<'d>) -> XdmResult<Seq<'d>> {
        let focus = match context {
            Some(i) => Focus { item: Some(i), position: 1, size: 1 },
            None => Focus::absent(),
        };
        let frame = Frame::new(d);
        self.root.eval(&Cx::new(focus, &frame))
    }

    /// Evaluate with a document's root node as the context item.
    pub fn evaluate_on<'d>(&self, doc: &'d xdm::Document) -> XdmResult<Seq<'d>> {
        self.evaluate(Some(Item::Node(doc.root_ref())))
    }
}

/// The code for a value that is no node where a node is required: XPath
/// 3.1's CODE_31 (XPTY0019 for E1 of a path, XPTY0020 for an axis step's
/// context item), and under 4.0 XPTY0004 — spec:xpath-40#id-path-operator “Path Operator (/)”, `If any item
/// in S1 is not a GNode, a type error is raised [err:XPTY0004]', and
/// spec:xpath-40#id-axis-steps “Axis Steps”, `If, after this conversion, the sequence contains a value that
/// is not a GNode', each with its change note `Error code … is replaced by
/// XPTY0004' (the CL's %REFUSE-NON-NODE-E1 and %GNODE-STEP-SELECTION; cl
/// plan-0356 group X).
fn non_node_code(cx: &Cx<'_, '_>, code_31: &'static str) -> &'static str {
    if cx.dynx().xp40.get() {
        "XPTY0004"
    } else {
        code_31
    }
}

fn node_of<'d>(item: &Item<'d>) -> XdmResult<NodeRef<'d>> {
    item.as_node().ok_or_else(|| XdmError::new("XPTY0019", "an axis step was applied to an item that is not a node"))
}

impl NameT {
    fn matches(&self, n: NodeRef<'_>) -> bool {
        // the namespace node of the default namespace has no name: `*`
        // still selects it (the axis's principal kind), as does `Q{}*`
        if n.kind() == NodeKind::Namespace && n.name().is_none() {
            return matches!(self, NameT::Any) || matches!(self, NameT::Ns(u) if u.is_empty());
        }
        let Some(q) = n.name() else { return false };
        self.admits(q)
    }

    /// Does the test select a node of that name?
    pub(crate) fn admits(&self, q: &xdm::tree::QName) -> bool {
        match self {
            NameT::Any => true,
            NameT::Local(l) => q.local.as_ref() == l && q.namespace.is_none(),
            NameT::Q(ns, l) => q.local.as_ref() == l && q.namespace.as_deref().unwrap_or("") == ns,
            NameT::Ns(ns) => q.namespace.as_deref().unwrap_or("") == ns,
            NameT::LocalAny(l) => q.local.as_ref() == l,
        }
    }
}

impl NodeTest {
    /// A name test admits the axis's principal node kind only (XPath 3.1
    /// §3.3.2.1): attributes on the attribute axis, elements elsewhere.
    pub(crate) fn matches(&self, axis: Axis, n: NodeRef<'_>) -> bool {
        match self {
            NodeTest::Name(t) => {
                let principal = match axis {
                    Axis::Attribute => NodeKind::Attribute,
                    Axis::Namespace => NodeKind::Namespace,
                    _ => NodeKind::Element,
                };
                n.kind() == principal && t.matches(n)
            }
            NodeTest::Kind(k) => k.matches(n),
            // EVAL::%XNODE-NAME-SELECTED-P (spec:xpath-40#id-selectors-for-xnodes
            // “Selectors for XNodes”): of the axis's principal kind, its node
            // name an xs:QName key or its local name a string-like key, under
            // atomic-equal; a key of any other type selects nothing
            NodeTest::Keys(keys) => {
                let principal = match axis {
                    Axis::Attribute => NodeKind::Attribute,
                    Axis::Namespace => NodeKind::Namespace,
                    _ => NodeKind::Element,
                };
                n.kind() == principal && keys.iter().any(|k| k.matches(n))
            }
        }
    }
}

/// A dynamic node test's keys: E evaluated once with an absent focus and
/// atomized (EVAL::%DYNAMIC-NODE-TEST-KEYS; spec:xpath-40#id-selectors-for-JNodes
/// “Selectors for JNodes”: `If E depends on the focus, a type error is
/// raised [err:XPDY0002]').
fn dynamic_keys<'d>(keys: &Expr, cx: &Cx<'_, 'd>) -> XdmResult<NodeTest> {
    let v = keys.eval(&cx.with_focus(Focus::absent()))?;
    Ok(NodeTest::Keys(
        funcs::atomize(v)?
            .into_iter()
            .filter_map(|i| match i {
                Item::Atomic(AtomicValue::QName(q)) => Some(NameT::Q(q.namespace.as_deref().unwrap_or("").to_string(), q.local.to_string())),
                Item::Atomic(AtomicValue::String(t, _) | AtomicValue::AnyUri(t) | AtomicValue::UntypedAtomic(t)) => Some(NameT::LocalAny(t.to_string())),
                _ => None,
            })
            .collect(),
    ))
}

pub(crate) fn is_reverse(axis: Axis) -> bool {
    matches!(axis, Axis::Parent | Axis::Ancestor | Axis::AncestorOrSelf | Axis::PrecedingSibling | Axis::Preceding)
}

/// Sort into document order and drop duplicates.
pub(crate) fn doc_order(mut out: Seq<'_>) -> Seq<'_> {
    out.sort_by_key(|i| i.as_node().map(|n| n.order_key()).unwrap_or((0, 0)));
    out.dedup_by(|a, b| match (a.as_node(), b.as_node()) {
        (Some(x), Some(y)) => x.is_same(&y),
        _ => false,
    });
    out
}

/// An axis step's name in a quota's refusal (cl plan-0469).
const AXIS_STEP: &str = "an axis step";

/// [`doc_order`] reading the deadline as it sorts (cl plan-0469, decision
/// 752): each item's order key taken once, runs of xdm::metered::DUE_EVERY
/// keys sorted whole, a read after each, then merged pass by pass in a tight
/// loop, the clock read once per DUE_EVERY keys merged (a local count, as
/// the character loops read it) — the same stable order, refused by name
/// once the deadline has passed. Until cl plan-0474 (decision 762) each
/// comparison computed both keys again and each merged item went through
/// two peekable iterators and a read: 405 ms where doc_order took 211.
fn doc_order_due(out: Seq<'_>) -> XdmResult<Seq<'_>> {
    let run = xdm::metered::DUE_EVERY as usize;
    let n = out.len();
    let mut keys: Vec<((u64, u64), u32)> = out.iter().enumerate().map(|(i, it)| (it.as_node().map(|n| n.order_key()).unwrap_or((0, 0)), i as u32)).collect();
    for r in keys.chunks_mut(run) {
        r.sort_by_key(|k| k.0);
        xdm::metered::due_n(r.len() * 12, AXIS_STEP)?;
    }
    let mut from = keys;
    let mut into = Vec::with_capacity(n);
    let mut width = run;
    while width < n {
        into.clear();
        let mut merged = 0usize;
        for lo in (0..n).step_by(2 * width) {
            let (mid, hi) = ((lo + width).min(n), (lo + 2 * width).min(n));
            let (mut i, mut j) = (lo, mid);
            while i < mid && j < hi {
                if from[j].0 < from[i].0 {
                    into.push(from[j]);
                    j += 1;
                } else {
                    into.push(from[i]);
                    i += 1;
                }
                merged += 1;
                if merged == run {
                    merged = 0;
                    xdm::metered::due_n(run, AXIS_STEP)?;
                }
            }
            into.extend_from_slice(&from[i..mid]);
            into.extend_from_slice(&from[j..hi]);
        }
        std::mem::swap(&mut from, &mut into);
        width *= 2;
    }
    let mut items: Vec<Option<Item<'_>>> = out.into_iter().map(Some).collect();
    let mut sorted: Seq<'_> = from.into_iter().map(|(_, i)| items[i as usize].take().expect("each index once")).collect();
    sorted.dedup_by(|a, b| match (a.as_node(), b.as_node()) {
        (Some(x), Some(y)) => x.is_same(&y),
        _ => false,
    });
    Ok(sorted)
}

/// The fewest items a filter's input has for an equality join's index to
/// be built over it.
const JOIN_MIN: usize = 16;

/// A join's index (cl plan-0645, decisions 1097 and 1116: the database
/// hash join and sort-merge join, adapted to XPath 3.1 §3.7.2, for what
/// hoisting leaves): for one predicate `E op H' (or `H op E') and one
/// filtered input of nodes, E's values in each item's focus with the
/// positions of the items holding them. Built at the filter's first
/// evaluation over that input, kept in the dynamic context, probed with
/// H's values at each later one; TABLE None when the input is not
/// indexable (E's values of more than one kind or of another, or E's
/// evaluation failing), so the pairs are compared, as before, without
/// asking again.
pub struct JoinIndex<'d> {
    /// The predicate's and its per-item side's addresses in the plan.
    at: (usize, usize),
    input: Vec<NodeRef<'d>>,
    table: Option<JoinTable>,
}

/// E's values over a join's input.
///
/// The technique: spec:doc-rust-joins#sorted-join (implements) “Order: a sorted side”.
pub enum JoinTable {
    /// Each xs:untypedAtomic or xs:string value, the positions holding it
    /// (the hash join's table: an `=' probed by H's strings).
    Strings(HashMap<Rc<str>, Vec<u32>>),
    /// Each xs:untypedAtomic or xs:string value's sort key in the default
    /// collation in force, the positions holding it — the hash join's table
    /// under a declared collation, whose equality is sort-key equality
    /// (xdm::collation::compare; cl plan-0666).
    Collated(HashMap<Vec<u32>, Vec<u32>>),
    /// Each xs:double value and the position holding it, by value, a NaN
    /// left out (the sort-merge join's sorted side: an ordered comparison,
    /// or an `=', probed by H's numbers).
    Doubles(Vec<(f64, u32)>),
    /// Each xs:integer value and the position holding it, by value — the
    /// sorted side over integer keys, probed by H's integers alone, compared
    /// exactly (cl plan-0666: CL's sort-merge join takes one numeric kind,
    /// integer or double, cl plan-0651 F4; route A took doubles alone).
    Integers(Vec<(xdm::value::Int, u32)>),
}

/// The dynamic context's equality join indexes, the most recent last, at
/// most [`JOINS_KEPT`]; emptied when a plan compiled at run time is
/// dropped (xsl:evaluate), as its addresses may be another's.
#[derive(Default)]
pub struct Joins<'d>(Vec<JoinIndex<'d>>);

const JOINS_KEPT: usize = 8;

impl Joins<'_> {
    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// The items of INPUT for which the predicate P, `PER_ITEM op H' or `H op
/// PER_ITEM' (FIXED_LEFT), holds, through P's join index over INPUT — None
/// when the index does not apply: a small input, XPath 4.0's comparison, a
/// per-item side reading anything but the
/// focus (a variable, current(), a function of the dynamic context: its
/// value could differ at the next evaluation), an input not of nodes, the
/// per-item values not all of one indexed kind, or H's values not what
/// that kind compares with each without a cast that can fail (the pairs
/// are then compared, their errors the base's): strings and untyped
/// values by `=', by code point (rt::compare_atomic) or, under a declared
/// default collation, by its sort keys (cl plan-0666); doubles by `=', `<',
/// `<=', `>' and `>=' against H's xs:double, xs:integer (promoted) and
/// xs:untypedAtomic (cast to xs:double, as rt::cast_pair casts it) values,
/// an ordered comparison holding against some value of H exactly when it
/// holds against H's greatest (for < and <=) or least (for > and >=).
///
/// The technique: spec:doc-rust-joins#hash-join (implements) “Equality: a hash join”.
#[allow(clippy::too_many_arguments)]
fn join<'d>(p: &Expr, per_item: &Expr, op: rt::Cmp, fixed_left: bool, bc: bool, input: &[Item<'d>], h: &[Item<'d>], cx: &Cx<'_, 'd>) -> Option<Seq<'d>> {
    let d = cx.dynx();
    if input.len() < JOIN_MIN || d.xp40.get() || matches!(op, rt::Cmp::Ne) || per_item.uses_dynamic() {
        return None;
    }
    // two strings compare in the default collation in force (cl plan-0666:
    // until then a declared one refused the index)
    let coll = funcs::comparison_collation(cx);
    let at = (p as *const Expr as usize, per_item as *const Expr as usize);
    let same = |nodes: &[NodeRef<'d>]| nodes.len() == input.len() && nodes.iter().zip(input).all(|(n, i)| i.as_node().is_some_and(|m| m.is_same(n)));
    let found = {
        let joins = d.joins.borrow();
        joins.0.iter().position(|ix| ix.at == at && same(&ix.input))
    };
    let k = match found {
        Some(k) => k,
        None => {
            let nodes: Vec<NodeRef<'d>> = input.iter().map(Item::as_node).collect::<Option<_>>()?;
            let table = join_table(per_item, input, cx, coll.as_ref());
            let mut joins = d.joins.borrow_mut();
            if joins.0.len() == JOINS_KEPT {
                joins.0.remove(0);
            }
            joins.0.push(JoinIndex { at, input: nodes, table });
            joins.0.len() - 1
        }
    };
    let joins = d.joins.borrow();
    let mut at: Vec<u32> = match joins.0[k].table.as_ref()? {
        JoinTable::Strings(table) => {
            if op != rt::Cmp::Eq {
                return None;
            }
            let mut at = Vec::new();
            for i in h {
                let Item::Atomic(AtomicValue::UntypedAtomic(s) | AtomicValue::String(s, _)) = i else { return None };
                if let Some(list) = table.get(&**s) {
                    at.extend_from_slice(list);
                }
            }
            at
        }
        JoinTable::Collated(table) => {
            if op != rt::Cmp::Eq {
                return None;
            }
            let c = coll.as_ref()?;
            let mut at = Vec::new();
            for i in h {
                let Item::Atomic(AtomicValue::UntypedAtomic(s) | AtomicValue::String(s, _)) = i else { return None };
                if let Some(list) = table.get(&xdm::collation::sort_key(s, c)) {
                    at.extend_from_slice(list);
                }
            }
            at
        }
        // under XPath 1.0's rules a number is a double (fn:number), which an
        // integer past 2^53 is not exactly: the pairs are compared
        JoinTable::Integers(_) if bc => return None,
        JoinTable::Integers(sorted) => {
            let mut xs = Vec::with_capacity(h.len());
            for i in h {
                let Item::Atomic(AtomicValue::Integer(n)) = i else { return None };
                xs.push(n);
            }
            let op = if fixed_left { flipped(op) } else { op };
            let below = |x: &xdm::value::Int| sorted.partition_point(|(e, _)| e < x);
            let upto = |x: &xdm::value::Int| sorted.partition_point(|(e, _)| e <= x);
            let mut at = Vec::new();
            if op == rt::Cmp::Eq {
                for x in xs {
                    at.extend(sorted[below(x)..upto(x)].iter().map(|&(_, k)| k));
                }
            } else if let Some(t) = match op {
                rt::Cmp::Lt | rt::Cmp::Le => xs.iter().copied().max(),
                _ => xs.iter().copied().min(),
            } {
                let range = match op {
                    rt::Cmp::Lt => &sorted[..below(t)],
                    rt::Cmp::Le => &sorted[..upto(t)],
                    rt::Cmp::Gt => &sorted[upto(t)..],
                    _ => &sorted[below(t)..],
                };
                at.extend(range.iter().map(|&(_, k)| k));
            }
            at
        }
        JoinTable::Doubles(sorted) => {
            let mut xs = Vec::with_capacity(h.len());
            for i in h {
                let x = match i {
                    Item::Atomic(AtomicValue::Double(x)) => *x,
                    Item::Atomic(a @ AtomicValue::Integer(_)) => rt::number(a),
                    Item::Atomic(AtomicValue::UntypedAtomic(s)) => rt::untyped_to_double(s).ok()?,
                    _ => return None,
                };
                if !x.is_nan() {
                    xs.push(x);
                }
            }
            // E op' X, E the per-item side on the left
            let op = if fixed_left { flipped(op) } else { op };
            let below = |x: f64| sorted.partition_point(|&(e, _)| e < x);
            let upto = |x: f64| sorted.partition_point(|&(e, _)| e <= x);
            let mut at = Vec::new();
            if op == rt::Cmp::Eq {
                for x in xs {
                    at.extend(sorted[below(x)..upto(x)].iter().map(|&(_, k)| k));
                }
            } else if let Some(t) = match op {
                rt::Cmp::Lt | rt::Cmp::Le => xs.iter().copied().reduce(f64::max),
                _ => xs.iter().copied().reduce(f64::min),
            } {
                let range = match op {
                    rt::Cmp::Lt => &sorted[..below(t)],
                    rt::Cmp::Le => &sorted[..upto(t)],
                    rt::Cmp::Gt => &sorted[upto(t)..],
                    _ => &sorted[below(t)..],
                };
                at.extend(range.iter().map(|&(_, k)| k));
            }
            at
        }
    };
    if at.len() > 1 {
        at.sort_unstable();
        at.dedup();
    }
    Some(at.into_iter().map(|k| input[k as usize].clone()).collect())
}

/// `A op B', a general comparison (XPath 3.1 §3.7.2), BC under XPath 1.0
/// compatibility mode's rules: two strings in the default collation in
/// force (cl plan-0666), its deadline's refusal remembered as a builtin's is
/// (cl plan-0469). Out of [`Expr::eval`]'s frame, which every level of a
/// recursion holds.
#[inline(never)]
fn general<'d>(op: rt::Cmp, a: &Expr, b: &Expr, bc: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let (a, b) = (a.eval(cx)?, b.eval(cx)?);
    let coll = funcs::comparison_collation(cx);
    let holds = if bc {
        cx.static_ns(|ns| funcs::general_compare_bc(&a, &b, op, ns, coll.as_ref()))
    } else {
        cx.static_ns(|ns| funcs::general_compare_gen_in(&a, &b, op, ns, cx.dynx().xp40.get(), coll.as_ref()))
    };
    Ok(rt::boolean(cx.dynx().meter.noted(holds)?))
}

/// `A op B', a value comparison (XPath 3.1 §3.7.1), two strings in the
/// default collation in force (cl plan-0666); out of [`Expr::eval`]'s frame.
#[inline(never)]
fn value<'d>(op: rt::Cmp, a: &Expr, b: &Expr, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let (a, b) = (a.eval(cx)?, b.eval(cx)?);
    funcs::value_compare_gen_in(&a, &b, op, cx.dynx().xp40.get(), funcs::comparison_collation(cx).as_ref())
}

/// OP with its operands exchanged: `H op E' as `E op\' H'.
fn flipped(op: rt::Cmp) -> rt::Cmp {
    match op {
        rt::Cmp::Lt => rt::Cmp::Gt,
        rt::Cmp::Le => rt::Cmp::Ge,
        rt::Cmp::Gt => rt::Cmp::Lt,
        rt::Cmp::Ge => rt::Cmp::Le,
        o => o,
    }
}

/// PER_ITEM's values over INPUT, each item in its focus, as a table of
/// the kind its first value has; None when a value is of another kind (or
/// of no indexed kind), or an evaluation fails.
fn join_table<'d>(per_item: &Expr, input: &[Item<'d>], cx: &Cx<'_, 'd>, coll: Option<&xdm::collation::Collation>) -> Option<JoinTable> {
    let mut strings: Option<HashMap<Rc<str>, Vec<u32>>> = None;
    let mut collated: Option<HashMap<Vec<u32>, Vec<u32>>> = None;
    let mut integers: Option<Vec<(xdm::value::Int, u32)>> = None;
    let mut doubles: Option<Vec<(f64, u32)>> = None;
    let size = input.len();
    for (k, item) in input.iter().enumerate() {
        let inner = cx.with_focus(Focus { item: Some(item.clone()), position: k + 1, size });
        let e = funcs::atomize(per_item.eval(&inner).ok()?).ok()?;
        for v in &e {
            match v {
                Item::Atomic(AtomicValue::UntypedAtomic(s) | AtomicValue::String(s, _)) if doubles.is_none() && coll.is_some() => {
                    let c = coll.expect("matched");
                    let list = collated.get_or_insert_with(HashMap::new).entry(xdm::collation::sort_key(s, c)).or_default();
                    if list.last() != Some(&(k as u32)) {
                        list.push(k as u32);
                    }
                }
                Item::Atomic(AtomicValue::UntypedAtomic(s) | AtomicValue::String(s, _)) if doubles.is_none() => {
                    let list = strings.get_or_insert_with(HashMap::new).entry(Rc::clone(s)).or_default();
                    if list.last() != Some(&(k as u32)) {
                        list.push(k as u32);
                    }
                }
                Item::Atomic(AtomicValue::Integer(n)) if strings.is_none() && collated.is_none() && doubles.is_none() => {
                    integers.get_or_insert_with(Vec::new).push((n.clone(), k as u32));
                }
                Item::Atomic(AtomicValue::Double(x)) if strings.is_none() && collated.is_none() && integers.is_none() => {
                    let list = doubles.get_or_insert_with(Vec::new);
                    if !x.is_nan() {
                        list.push((*x, k as u32));
                    }
                }
                _ => return None,
            }
        }
    }
    if let Some(t) = collated {
        return Some(JoinTable::Collated(t));
    }
    if let Some(mut v) = integers {
        v.sort_by(|a, b| a.0.cmp(&b.0));
        return Some(JoinTable::Integers(v));
    }
    Some(match (strings, doubles) {
        (Some(t), _) => JoinTable::Strings(t),
        (None, Some(mut v)) => {
            v.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("no NaN here"));
            JoinTable::Doubles(v)
        }
        // no value at all: nothing an equality or an order can hold for
        (None, None) => JoinTable::Doubles(Vec::new()),
    })
}

/// PREDS over INPUT in order, each renumbering the survivors.
fn apply_preds<'d>(input: Seq<'d>, preds: &[Expr], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    apply_preds_in(input, preds, cx, &Hoisted::default())
}

/// The focus-free sides of a step's general comparison predicates, each
/// evaluated once for the whole step (cl plan-0645): every context node's
/// filter in one evaluation of the step shares them, as each reads only
/// what all of them share. By the predicate's place, decided at its first
/// ask: no such side; that side's value (atomized when it is nodes) and
/// whether it is the left operand; or its evaluation failed (the per-item
/// loop then raises what it raised).
///
/// The technique: spec:doc-rust-joins#hoisting (implements) “One side is evaluated once”.
#[derive(Default)]
struct Hoisted<'d>(std::cell::RefCell<Vec<(usize, Option<(Seq<'d>, bool)>)>>);

impl<'d> Hoisted<'d> {
    /// Predicate J's focus-free side H and whether it is the left operand
    /// of `A op B', when exactly one of A and B reads the focus and H's
    /// evaluation did not fail.
    fn side(&self, j: usize, a: &Expr, b: &Expr, cx: &Cx<'_, 'd>) -> Option<(Seq<'d>, bool)> {
        if let Some((_, v)) = self.0.borrow().iter().find(|(k, _)| *k == j) {
            return v.clone();
        }
        let v = if a.uses_focus() == b.uses_focus() {
            None
        } else {
            let (fixed, left) = if a.uses_focus() { (b, false) } else { (a, true) };
            // kept atomized when it is nodes (a node's string value was an
            // allocation a comparison); an error atomizing it left to the
            // comparison that would have raised it
            fixed.eval(cx).ok().map(|v| (if !v.is_empty() && v.iter().all(|i| matches!(i, Item::Node(_))) { funcs::atomize(v.clone()).unwrap_or(v) } else { v }, left))
        };
        self.0.borrow_mut().push((j, v.clone()));
        v
    }
}

/// [`apply_preds`] with HOISTED, the step's table of focus-free sides.
fn apply_preds_in<'d>(mut input: Seq<'d>, preds: &[Expr], cx: &Cx<'_, 'd>, hoisted: &Hoisted<'d>) -> XdmResult<Seq<'d>> {
    for (j, p) in preds.iter().enumerate() {
        // A constant integer predicate selects by position without a focus.
        if let Expr::Const(c) = p {
            if let [Frozen::Integer(i)] = c.as_slice() {
                input = if *i >= 1 && (*i as usize) <= input.len() { vec![input.swap_remove(*i as usize - 1)] } else { Vec::new() };
                continue;
            }
        }
        // A predicate that reads no focus has one value for every item
        // (cl plan-0600): evaluated once — only over a non-empty input, as
        // the loop below would — rather than once an item.
        if !p.uses_focus() {
            if input.is_empty() {
                continue;
            }
            let v = funcs::prim(p.eval(cx)?);
            input = match focus_free_selects(&v, input.len())? {
                Selects::One(k) => vec![input.swap_remove(k - 1)],
                Selects::All => input,
                Selects::None => Vec::new(),
            };
            continue;
        }
        // A general comparison one side of which reads no focus: that side
        // evaluated once for the filter, not once an item (cl plan-0645; the
        // functional description's section 5(a)) — its evaluation failing,
        // the filter is left to the per-item loop, whose errors are the
        // ones it raised
        if let Expr::General(op, a, b) | Expr::GeneralBc(op, a, b) = p {
            let bc = matches!(p, Expr::GeneralBc(..));
            if !input.is_empty() {
                if let Some((h, fixed_left)) = hoisted.side(j, a, b, cx) {
                    let per_item = if fixed_left { b } else { a };
                    // through its join index, when one applies
                    if let Some(kept) = join(p, per_item, *op, fixed_left, bc, &input, &h, cx) {
                        input = kept;
                        continue;
                    }
                    input = compare_each(input, *op, bc, &h, per_item, fixed_left, cx)?;
                    continue;
                }
            }
        }
        let size = input.len();
        let mut out = Vec::new();
        for (i, item) in input.into_iter().enumerate() {
            let inner = cx.with_focus(Focus { item: Some(item), position: i + 1, size });
            if predicate_in(p, &inner)? {
                out.extend(inner.focus.item);
            }
        }
        input = out;
    }
    Ok(input)
}

/// The items of INPUT for which `H op E' holds (`E op H' when FIXED_LEFT
/// is false), H the predicate's focus-free side already evaluated and E
/// evaluated in each item's focus, compared as Expr::General compares
/// (XPath 3.1 §3.7.2; its deadline's refusal noted).
#[allow(clippy::too_many_arguments)]
fn compare_each<'d>(input: Seq<'d>, op: rt::Cmp, bc: bool, h: &[Item<'d>], per_item: &Expr, fixed_left: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let size = input.len();
    let mut out = Vec::new();
    let coll = funcs::comparison_collation(cx);
    for (i, item) in input.into_iter().enumerate() {
        let inner = cx.with_focus(Focus { item: Some(item), position: i + 1, size });
        let e = per_item.eval(&inner)?;
        let (l, r) = if fixed_left { (h, &e[..]) } else { (&e[..], h) };
        let holds = if bc {
            cx.static_ns(|ns| funcs::general_compare_bc(l, r, op, ns, coll.as_ref()))
        } else {
            cx.static_ns(|ns| funcs::general_compare_gen_in(l, r, op, ns, cx.dynx().xp40.get(), coll.as_ref()))
        };
        if cx.dynx().meter.noted(holds)? {
            out.extend(inner.focus.item);
        }
    }
    Ok(out)
}

/// Does predicate P hold in INNER, the focus of one item (XPath 3.1
/// §3.3.2)? A path of node steps needs only its first node for its
/// effective boolean value (cl plan-0600): it is walked until one is found,
/// never collected.
pub fn predicate_in<'d>(p: &Expr, inner: &Cx<'_, 'd>) -> XdmResult<bool> {
    if let Some(found) = node_path_exists(p, inner) {
        return found;
    }
    let v = funcs::prim(p.eval(inner)?);
    rt::predicate_holds(&v, &inner.focus)
}

/// Whether the path P selects a node, where P is `/` or an axis step
/// followed by axis steps without predicates — a value of nodes alone,
/// whose effective boolean value is whether it has one (XPath 3.1 §2.4.3).
/// The head is evaluated as the whole path would evaluate it (its errors
/// the same); the later steps are walked depth first, in document order,
/// stopping at the first node the last one selects. None: not that shape.
fn node_path_exists<'d>(p: &Expr, cx: &Cx<'_, 'd>) -> Option<XdmResult<bool>> {
    let steps: &[Expr] = match p {
        Expr::Path(steps) => steps,
        _ => return None,
    };
    let (head, rest) = steps.split_first()?;
    if !matches!(head, Expr::Root | Expr::Step { .. }) || rest.is_empty() || rest.iter().any(|s| !matches!(s, Expr::Step { preds, .. } if preds.is_empty())) {
        return None;
    }
    fn reach<'d>(n: NodeRef<'d>, rest: &[Expr]) -> bool {
        let Some((Expr::Step { axis, test, .. }, later)) = rest.split_first() else { return true };
        any_on_axis(n, *axis, &mut |c| test.matches(*axis, c) && reach(c, later))
    }
    Some((|| {
        for item in head.eval(cx)? {
            if reach(node_of(&item)?, rest) {
                return Ok(true);
            }
        }
        Ok(false)
    })())
}

/// Does F hold for a node on N's AXIS, in axis order, stopping at the
/// first that does? The forward axes walked; the others through
/// [`rt::axis_nodes`].
fn any_on_axis<'d>(n: NodeRef<'d>, axis: Axis, f: &mut dyn FnMut(NodeRef<'d>) -> bool) -> bool {
    match axis {
        Axis::Child => n.children().any(|c| f(c)),
        Axis::Attribute => n.attributes().any(|a| f(a)),
        Axis::SelfAxis => f(n),
        Axis::Parent => match n.parent() {
            Some(p) => f(p),
            None => false,
        },
        // on the kernel's worklist, not the stack (cl plan-0637)
        Axis::Descendant => n.any_descendant(f),
        Axis::DescendantOrSelf => f(n) || any_on_axis(n, Axis::Descendant, f),
        other => rt::axis_nodes(n, other).into_iter().any(|c| f(c)),
    }
}

/// What a predicate's value V, the same at every position, keeps of SIZE
/// items.
enum Selects {
    /// The item at this position (from 1).
    One(usize),
    All,
    None,
}

/// XPath 3.1 §3.3.3 for a value that does not depend on the focus: a
/// numeric value keeps the one item whose position equals it — the
/// candidate's position checked by [`rt::predicate_holds`] itself, so the
/// rule is the loop's — and any other value its effective boolean value's
/// all or none.
fn focus_free_selects(v: &[Item<'_>], size: usize) -> XdmResult<Selects> {
    let at = |position: usize| Focus { item: None, position, size };
    if let [Item::Atomic(a @ (AtomicValue::Integer(_) | AtomicValue::Double(_) | AtomicValue::Float(_) | AtomicValue::Decimal(_)))] = v {
        let x = rt::number(a);
        if !(x >= 1.0 && x <= size as f64) {
            return Ok(Selects::None);
        }
        let k = x.round() as usize;
        return Ok(if rt::predicate_holds(v, &at(k))? { Selects::One(k) } else { Selects::None });
    }
    Ok(if rt::predicate_holds(v, &at(1))? { Selects::All } else { Selects::None })
}

/// `$V[P]…' where P reads no focus (cl plan-0600): the variable's value
/// borrowed — its length read, then the one item P selects cloned — never
/// cloned whole to keep one item of it. None: not that shape.
fn filter_variable<'d>(base: &Expr, preds: &[Expr], cx: &Cx<'_, 'd>) -> Option<XdmResult<Seq<'d>>> {
    filter_variable_in(base, preds, cx, None)
}

/// [`filter_variable`], the one item it keeps pushed onto INTO when there
/// is one (cl plan-0645: a for's body, `$x[$i]' or `$x[$i][1]', appended
/// without a sequence of its own), its answer then empty.
fn filter_variable_in<'d>(base: &Expr, preds: &[Expr], cx: &Cx<'_, 'd>, into: Option<&mut Seq<'d>>) -> Option<XdmResult<Seq<'d>>> {
    let [first, rest @ ..] = preds else { return None };
    if !matches!(base, Expr::Local(_) | Expr::Captured(_)) || first.uses_focus() {
        return None;
    }
    let with = |f: &mut dyn FnMut(&[Item<'d>]) -> Seq<'d>| match base {
        Expr::Local(i) => f(&cx.frame.locals.borrow()[*i]),
        Expr::Captured(i) => f(&cx.frame.captured[*i]),
        _ => unreachable!("a variable"),
    };
    let size = match base {
        Expr::Local(i) => cx.frame.locals.borrow()[*i].len(),
        Expr::Captured(i) => cx.frame.captured[*i].len(),
        _ => unreachable!("a variable"),
    };
    if size == 0 {
        return Some(Ok(Vec::new()));
    }
    Some((|| {
        // a predicate that is a variable of one item read in place, never
        // cloned into a sequence of its own (cl plan-0645: `$x[$i]' in a
        // loop); any other evaluated with no borrow held, as it may bind
        // locals
        let one = match first {
            Expr::Local(j) => match cx.frame.locals.borrow()[*j].as_slice() {
                [i] => Some(i.clone()),
                _ => None,
            },
            Expr::Captured(j) => match cx.frame.captured[*j].as_slice() {
                [i] => Some(i.clone()),
                _ => None,
            },
            _ => None,
        };
        if one.is_some() {
            // the step its evaluation would have taken (cl plan-0445)
            cx.dynx().meter.tick()?;
        }
        let owned;
        let v: &[Item<'d>] = match &one {
            Some(Item::Atomic(AtomicValue::DerivedInteger(..))) | None => {
                owned = funcs::prim(match one {
                    Some(i) => vec![i],
                    None => first.eval(cx)?,
                });
                &owned
            }
            Some(i) => std::slice::from_ref(i),
        };
        let kept = match focus_free_selects(v, size)? {
            Selects::One(k) => {
                // the later predicates each `[1]', which keep one item
                if let Some(out) = into {
                    if rest.iter().all(|p| matches!(p, Expr::Const(c) if matches!(c.as_slice(), [Frozen::Integer(1)]))) {
                        with(&mut |s| {
                            out.push(s[k - 1].clone());
                            Vec::new()
                        });
                        return Ok(Vec::new());
                    }
                }
                with(&mut |s| vec![s[k - 1].clone()])
            }
            Selects::All => with(&mut |s| s.to_vec()),
            Selects::None => Vec::new(),
        };
        apply_preds(kept, rest, cx)
    })())
}

/// How many of a step's first positions predicate P can keep, when it
/// keeps no other (cl plan-0645): `position() < k', `position() <= k',
/// `position() = k' (lt, le, eq too) or the same with its operands the
/// other way round (`k > position()'), k a constant integer — what
/// xsltmark-trend's `preceding-sibling::val[position() < 4]' asks.
fn position_prefix(p: &Expr) -> Option<i64> {
    let (op, a, b) = match p {
        Expr::General(op, a, b) | Expr::GeneralBc(op, a, b) | Expr::Value(op, a, b) => (*op, &**a, &**b),
        _ => return None,
    };
    let position = |e: &Expr| matches!(e, Expr::Call(f, args) if args.is_empty() && matches!(f.body, funcs::F::Position));
    let integer = |e: &Expr| match e {
        Expr::Const(c) => match c.as_slice() {
            [Frozen::Integer(k)] => Some(*k),
            _ => None,
        },
        _ => None,
    };
    let (op, k) = if position(a) {
        (op, integer(b)?)
    } else if position(b) {
        let mirrored = match op {
            rt::Cmp::Lt => rt::Cmp::Gt,
            rt::Cmp::Le => rt::Cmp::Ge,
            rt::Cmp::Gt => rt::Cmp::Lt,
            rt::Cmp::Ge => rt::Cmp::Le,
            o => o,
        };
        (mirrored, integer(a)?)
    } else {
        return None;
    };
    match op {
        rt::Cmp::Lt => Some(k.saturating_sub(1)),
        rt::Cmp::Le | rt::Cmp::Eq => Some(k),
        _ => None,
    }
}

/// One axis step from one node: the axis's nodes in axis order, tested,
/// then the predicates counted in that order.
fn step_from<'d>(n: NodeRef<'d>, axis: Axis, test: &NodeTest, preds: &[Expr], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    step_from_in(n, axis, test, preds, cx, &Hoisted::default())
}

/// [`step_from`] with HOISTED, the step's table of focus-free sides.
fn step_from_in<'d>(n: NodeRef<'d>, axis: Axis, test: &NodeTest, preds: &[Expr], cx: &Cx<'_, 'd>, hoisted: &Hoisted<'d>) -> XdmResult<Seq<'d>> {
    // A constant integer first predicate keeps the K-th node the test
    // passes, in axis order (XPath 3.1 §3.3.3): the axis walked only to it
    // (cl plan-0630), never collected first — `following-sibling::row[4]'
    // from each of N rows was N²
    if let Some(Expr::Const(c)) = preds.first() {
        if let [Frozen::Integer(k)] = c.as_slice() {
            let mut out: Seq<'d> = Vec::new();
            let mut left = *k;
            let mut kth = |c: NodeRef<'d>| {
                if test.matches(axis, c) {
                    left -= 1;
                    if left == 0 {
                        out.push(Item::Node(c));
                        return true;
                    }
                }
                false
            };
            if *k >= 1 {
                match axis {
                    Axis::FollowingSibling => _ = n.following_siblings().any(&mut kth),
                    Axis::PrecedingSibling => _ = n.preceding_siblings().any(&mut kth),
                    _ => _ = any_on_axis(n, axis, &mut kth),
                }
            }
            return apply_preds_in(out, &preds[1..], cx, hoisted);
        }
    }
    // A first predicate that keeps none past the M-th position: the axis
    // walked only to the M-th node the test passes (cl plan-0645), the
    // predicates then counted over those as over the whole — the first
    // reads the position alone, so the size it is not given is not read
    if let Some(m) = preds.first().and_then(position_prefix) {
        let mut out: Seq<'d> = Vec::new();
        if m >= 1 {
            let mut left = m;
            let mut upto = |c: NodeRef<'d>| {
                if test.matches(axis, c) {
                    out.push(Item::Node(c));
                    left -= 1;
                }
                left == 0
            };
            match axis {
                Axis::FollowingSibling => _ = n.following_siblings().any(&mut upto),
                Axis::PrecedingSibling => _ = n.preceding_siblings().any(&mut upto),
                _ => _ = any_on_axis(n, axis, &mut upto),
            }
        }
        return apply_preds_in(out, preds, cx, hoisted);
    }
    let mut out: Seq<'d> = Vec::new();
    match axis {
        Axis::Child => out.extend(n.children().filter(|c| test.matches(axis, *c)).map(Item::Node)),
        Axis::Attribute => out.extend(n.attributes().filter(|c| test.matches(axis, *c)).map(Item::Node)),
        Axis::SelfAxis => {
            if test.matches(axis, n) {
                out.push(Item::Node(n))
            }
        }
        Axis::Parent => out.extend(n.parent().filter(|p| test.matches(axis, *p)).map(Item::Node)),
        // the descendants walked, only those the test passes kept (cl
        // plan-0600): never every descendant collected first
        Axis::Descendant | Axis::DescendantOrSelf => {
            any_on_axis(n, axis, &mut |c| {
                if test.matches(axis, c) {
                    out.push(Item::Node(c));
                }
                false
            });
        }
        other => out.extend(rt::axis_nodes(n, other).into_iter().filter(|c| test.matches(axis, *c)).map(Item::Node)),
    }
    if preds.is_empty() {
        return Ok(out);
    }
    let kept = apply_preds_in(out, preds, cx, hoisted)?;
    Ok(kept)
}

/// Is INPUT two or more nodes, children of one parent, in document order?
fn siblings_in_order(input: &[Item<'_>]) -> bool {
    let Some(Item::Node(first)) = input.first() else { return false };
    let Some(parent) = first.parent() else { return false };
    input.len() > 1
        && input.windows(2).all(|w| match (&w[0], &w[1]) {
            (Item::Node(x), Item::Node(y)) => y.parent().is_some_and(|q| q.is_same(&parent)) && x.order_key() < y.order_key(),
            _ => false,
        })
}

fn step<'d>(input: &[Item<'d>], axis: Axis, test: &NodeTest, preds: &[Expr], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    if let [one] = input {
        let mut out = step_from(node_of(one)?, axis, test, preds, cx)?;
        if is_reverse(axis) {
            out.reverse();
        }
        return Ok(out);
    }
    // A child or attribute step from siblings in document order whose one
    // predicate a join index can take: the predicate applied once over the
    // step's whole result (cl plan-0645) — the siblings' children, in that
    // order, are the result in document order and the order the per-node
    // filters met them in, and a predicate that reads no position or size
    // keeps the same of them either way — so the step's result is the
    // join's input, the same at each evaluation of the step
    if let ([p @ (Expr::General(_, a, b) | Expr::GeneralBc(_, a, b))], Axis::Child | Axis::Attribute) = (preds, axis) {
        if a.uses_focus() != b.uses_focus() {
            let per_item = if a.uses_focus() { a } else { b };
            if !per_item.uses_position() && !per_item.uses_dynamic() && siblings_in_order(input) {
                let all = step(input, axis, test, &[], cx)?;
                return apply_preds(all, std::slice::from_ref(p), cx);
            }
        }
    }
    // each node's results asked for before they are added, and the
    // deadline read (cl plan-0469, decisions 751 and 752): a descendant step
    // over N nested nodes holds about N²/2 items before document order
    // removes the duplicates
    let meter = &cx.dynx().meter;
    let mut out = Vec::new();
    // the predicates' focus-free sides shared by every node's filter (cl
    // plan-0645)
    let hoisted = Hoisted::default();
    for item in input {
        let next = step_from_in(node_of(item)?, axis, test, preds, cx, &hoisted)?;
        // the result's growth asked for as the vector will make it: to
        // twice its capacity, past what NEXT needs
        if meter.asks() && out.len() + next.len() > out.capacity() {
            let want = (out.len() + next.len()).max(2 * out.capacity());
            meter.ask(want.saturating_mul(funcs::ITEM), AXIS_STEP)?;
            out.reserve_exact(want - out.len());
        }
        meter.noted(xdm::metered::due_n(next.len().max(1), AXIS_STEP))?;
        out.extend(next);
    }
    if xdm::metered::deadline_held().is_some() {
        return meter.noted(doc_order_due(out));
    }
    Ok(doc_order(out))
}

/// A path step's left side: nodes, or the step's error.
fn path_input(input: &[Item<'_>], cx: &Cx<'_, '_>) -> XdmResult<()> {
    if input.iter().any(|i| i.as_node().is_none()) {
        if cx.dynx().xp40.get() && input.iter().any(|i| matches!(i, Item::Map(_) | Item::Array(_))) {
            return Err(XdmError::new(crate::plan::NOT_YET, "JNode: a path over a map or an array (fn:jtree's JNodes, which this port has not)"));
        }
        return Err(XdmError::new(non_node_code(cx, "XPTY0019"), "the left side of a path step is not a sequence of nodes"));
    }
    Ok(())
}

/// One path step applied to every item of INPUT.
fn path_step<'d>(input: Seq<'d>, e: &Expr, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    // E1/E2: E1 is nodes (XPath 3.1 §3.3.1.1; K2-Axes-50 `1/3`); under 4.0
    // a map or an array there is wrapped by fn:jtree (spec:fn-40#func-jtree “fn:jtree”: `if
    // the left-hand operand of the / operator … includes maps or arrays,
    // these are wrapped'), a JNode this kernel has not: not yet, not
    // XPTY0019 (cl plan-0234: with fn:jkey and fn:jvalue given bodies, the
    // cases that reach them through such a path stay not-yet)
    path_input(&input, cx)?;
    match e {
        Expr::Step { axis, test, preds } => step(&input, *axis, test, preds, cx),
        Expr::DynStep { axis, keys, preds } => step(&input, *axis, &dynamic_keys(keys, cx)?, preds, cx),
        other => rt::path_expr_step(input, |f| other.eval(&cx.with_focus(f.clone()))),
    }
}

fn atomic_seq<'d>(seq: Seq<'d>) -> XdmResult<Seq<'d>> {
    funcs::atomize(seq)
}

/// `A to B`, its items asked for before they are built (cl plan-0458); a
/// range past the kernel's own limit (funcs::RANGE_LIMIT) is that limit's
/// to refuse, which allocates nothing.
fn range_asked<'d>(a: &[Item<'d>], b: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let meter = &cx.dynx().meter;
    if meter.asks() {
        if let ([x], [y]) = (a, b) {
            let n = match (x.atomize(), y.atomize()) {
                (Ok(AtomicValue::Integer(x) | AtomicValue::DerivedInteger(x, _)), Ok(AtomicValue::Integer(y) | AtomicValue::DerivedInteger(y, _))) => y.sub(&x).to_i64().map_or(0, |d| d.saturating_add(1).max(0)),
                _ => 0,
            };
            if n <= funcs::RANGE_LIMIT {
                meter.ask((n as usize).saturating_mul(funcs::ITEM), "to")?;
            }
        }
    }
    funcs::range(a, b)
}

impl Expr {
    pub fn eval<'d>(&self, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
        // one step against the host's quota (cl plan-0445)
        cx.dynx().meter.tick()?;
        let f = &cx.focus;
        match self {
            Expr::Const(c) => Ok(Expr::konst(c)),
            Expr::Empty => Ok(Vec::new()),
            Expr::ContextItem => f.context(),
            Expr::Limit(code, what) => Err(crate::plan::limit_error(code, what)),
            Expr::Compat10(e, crate::plan::Compat::Arith) => {
                // XPath 3.1 §3.5 in compatibility mode: empty is NaN, the
                // first item's atomization kept, and a boolean, string,
                // decimal, float or untypedAtomic converted by fn:number (cl
                // plan-0729); a double, the common case, is the operand's own
                // sequence, nothing allocated
                let seq = e.eval(cx)?;
                let Some(first) = seq.first() else { return Ok(vec![Item::Atomic(AtomicValue::Double(f64::NAN))]) };
                if seq.len() == 1 && matches!(first, Item::Atomic(AtomicValue::Double(_))) {
                    return Ok(seq);
                }
                match first.atomize()? {
                    a @ (AtomicValue::Boolean(_)
                    | AtomicValue::String(..)
                    | AtomicValue::UntypedAtomic(_)
                    | AtomicValue::Integer(_)
                    | AtomicValue::DerivedInteger(..)
                    | AtomicValue::Decimal(_)
                    | AtomicValue::Float(_)) => rt::fn_number_body(std::slice::from_ref(&Item::Atomic(a)), false),
                    a => Ok(vec![Item::Atomic(a)]),
                }
            }
            Expr::Compat10(e, k) => {
                let first: Seq<'d> = e.eval(cx)?.into_iter().take(1).collect();
                match k {
                    crate::plan::Compat::Arith => unreachable!("matched above"),
                    crate::plan::Compat::First => Ok(first),
                    crate::plan::Compat::Str => rt::fn_string_body(&first),
                    crate::plan::Compat::Num => rt::fn_number_body(&first, false),
                }
            }
            Expr::Root => {
                // under 4.0 `/' from a map or an array is jtree(N)'s root
                // (spec:xpath-40#id-absolute-single-slash “Absolute Path Expressions: Single Slash”), a JNode this kernel has not: not
                // yet, as an axis step's; from any other non-node
                // `Otherwise, a type error is raised [err:XPTY0004]' (cl
                // plan-0356 group X; the CL engine says XPDY0002 here, its
                // qt4 case PathExpr-30 booked :fail)
                let item = f.context_item()?;
                if cx.dynx().xp40.get() && matches!(item, Item::Map(_) | Item::Array(_)) {
                    return Err(XdmError::new(crate::plan::NOT_YET, "JNode: an absolute path from a map or an array (fn:jtree's JNodes, which this port has not)"));
                }
                let n = item.as_node().ok_or_else(|| XdmError::new(non_node_code(cx, "XPTY0020"), "the context item is not a node"))?;
                let mut r = n;
                while let Some(p) = r.parent() {
                    r = p;
                }
                if r.kind() != NodeKind::Document {
                    return Err(XdmError::new("XPDY0050", "the root of the context node's tree is not a document node"));
                }
                Ok(vec![Item::Node(r)])
            }
            Expr::Seq(items) => {
                let mut out = Vec::new();
                for e in items {
                    out.extend(e.eval(cx)?);
                }
                Ok(out)
            }
            Expr::Arith(op, a, b) => funcs::arith(&a.eval(cx)?, &b.eval(cx)?, *op),
            Expr::Unary { negate, operand } => funcs::unary(&operand.eval(cx)?, *negate),
            Expr::General(op, a, b) => general(*op, a, b, false, cx),
            Expr::GeneralBc(op, a, b) => general(*op, a, b, true, cx),
            Expr::GeneralRange { op, value, from, to, range_left } => {
                let (from, to) = (atomic_seq(from.eval(cx)?)?, atomic_seq(to.eval(cx)?)?);
                let value = value.eval(cx)?;
                if let Some(holds) = funcs::range_compare(&value, &from, &to, *op, *range_left) {
                    return Ok(rt::boolean(holds));
                }
                let range = range_asked(&from, &to, cx)?;
                let (a, b) = if *range_left { (&range, &value) } else { (&value, &range) };
                let coll = funcs::comparison_collation(cx);
                Ok(rt::boolean(cx.dynx().meter.noted(funcs::general_compare_gen_in(a, b, *op, &funcs::STATIC_NS, cx.dynx().xp40.get(), coll.as_ref()))?))
            }
            Expr::Value(op, a, b) => value(*op, a, b, cx),
            Expr::Node(op, a, b) => rt::node_compare(&a.eval(cx)?, &b.eval(cx)?, *op),
            Expr::And(a, b) => Ok(rt::boolean(funcs::ebv(&a.eval(cx)?)? && funcs::ebv(&b.eval(cx)?)?)),
            Expr::Or(a, b) => Ok(rt::boolean(funcs::ebv(&a.eval(cx)?)? || funcs::ebv(&b.eval(cx)?)?)),
            Expr::If(c, t, e) => {
                if funcs::ebv(&c.eval(cx)?)? {
                    t.eval(cx)
                } else {
                    e.eval(cx)
                }
            }
            Expr::Range(a, b) => range_asked(&atomic_seq(a.eval(cx)?)?, &atomic_seq(b.eval(cx)?)?, cx),
            Expr::Concat(a, b) => {
                let (a, b) = (a.eval(cx)?, b.eval(cx)?);
                let meter = &cx.dynx().meter;
                if meter.asks() {
                    meter.ask(a.iter().chain(&b).map(funcs::text_len).sum(), "||")?;
                }
                funcs::string_concat(a, b)
            }
            Expr::SimpleMap(a, b) => {
                let input = a.eval(cx)?;
                let size = input.len();
                let mut out = Vec::new();
                for (i, item) in input.into_iter().enumerate() {
                    out.extend(b.eval(&cx.with_focus(Focus { item: Some(item), position: i + 1, size }))?);
                }
                Ok(out)
            }
            Expr::Union(a, b) => rt::union(&a.eval(cx)?, &b.eval(cx)?),
            Expr::Intersect(a, b) | Expr::Except(a, b) => {
                let (x, y) = (a.eval(cx)?, b.eval(cx)?);
                let nodes = |s: &Seq<'d>| -> XdmResult<()> {
                    if s.iter().all(|i| i.as_node().is_some()) {
                        Ok(())
                    } else {
                        Err(XdmError::new("XPTY0004", "an operand of intersect / except is not a sequence of nodes"))
                    }
                };
                nodes(&x)?;
                nodes(&y)?;
                let keep = matches!(self, Expr::Intersect(..));
                let out: Seq<'d> = x
                    .into_iter()
                    .filter(|i| {
                        let n = i.as_node().expect("checked");
                        y.iter().any(|j| j.as_node().is_some_and(|m| m.is_same(&n))) == keep
                    })
                    .collect();
                Ok(doc_order(out))
            }
            Expr::Path(steps) => {
                let mut cur = steps[0].eval(cx)?;
                let mut i = 1;
                while i < steps.len() {
                    // `//E': descendant-or-self::node()/child::E is
                    // descendant::E where E's predicates read no position
                    // (cl plan-0600) — one walk, not every node's children
                    if let (Expr::Step { axis: Axis::DescendantOrSelf, test: NodeTest::Kind(KindT::AnyNode), preds: none }, Some(Expr::Step { axis: Axis::Child, test, preds })) = (&steps[i], steps.get(i + 1)) {
                        if none.is_empty() && !preds.iter().any(Expr::may_be_positional) {
                            path_input(&cur, cx)?;
                            cur = step(&cur, Axis::Descendant, test, preds, cx)?;
                            i += 2;
                            continue;
                        }
                    }
                    cur = path_step(cur, &steps[i], cx)?;
                    i += 1;
                }
                Ok(cur)
            }
            Expr::DynStep { axis, keys, preds } => {
                let item = f.context_item()?;
                if cx.dynx().xp40.get() && matches!(item, Item::Map(_) | Item::Array(_)) {
                    return Err(XdmError::new(crate::plan::NOT_YET, "JNode: an axis step from a map or an array (fn:jtree's JNodes, which this port has not)"));
                }
                let n = item.as_node().ok_or_else(|| XdmError::new(non_node_code(cx, "XPTY0020"), "the context item of an axis step is not a node"))?;
                let mut out = step_from(n, *axis, &dynamic_keys(keys, cx)?, preds, cx)?;
                if is_reverse(*axis) {
                    out.reverse();
                }
                Ok(out)
            }
            Expr::Step { axis, test, preds } => {
                let item = f.context_item()?;
                // under 4.0 an axis step from a map or an array starts at
                // its jtree (spec:xpath-40#id-axis-steps “Axis Steps”), a JNode this kernel has not:
                // not yet (cl plan-0234), as path_step's left side
                if cx.dynx().xp40.get() && matches!(item, Item::Map(_) | Item::Array(_)) {
                    return Err(XdmError::new(crate::plan::NOT_YET, "JNode: an axis step from a map or an array (fn:jtree's JNodes, which this port has not)"));
                }
                let n = item.as_node().ok_or_else(|| XdmError::new(non_node_code(cx, "XPTY0020"), "the context item of an axis step is not a node"))?;
                let mut out = step_from(n, *axis, test, preds, cx)?;
                if is_reverse(*axis) {
                    out.reverse();
                }
                Ok(out)
            }
            Expr::ItemStep => {
                // the item axis from what this port holds (Compiler::item_step)
                let item = f.context_item()?;
                if cx.dynx().xp40.get() && matches!(item, Item::Map(_) | Item::Array(_)) {
                    return Err(XdmError::new(crate::plan::NOT_YET, "JNode: an item step from a map or an array (fn:jtree's JNodes, which this port has not)"));
                }
                if item.as_node().is_some() {
                    return Err(XdmError::new("XPTY0004", "the item axis is applied to an XNode"));
                }
                Err(XdmError::new(non_node_code(cx, "XPTY0020"), "the context item of an axis step is not a node"))
            }
            Expr::Filter(base, preds) => match filter_variable(base, preds, cx) {
                Some(r) => r,
                None => apply_preds(base.eval(cx)?, preds, cx),
            },
            Expr::Lookup(base, key) => funcs::lookup(base.eval(cx)?, key, cx),
            Expr::Call(b, args) => b.call(args, cx),
            // a reference to a focus-dependent function (fn:string#0)
            // captures the focus it is made in (XPath 3.1 §3.1.6)
            Expr::FnRef(b, arity) if b.uses_focus() => {
                let mut item = b.function_item(*arity);
                funcs::capture_focus(&mut item, f);
                Ok(item)
            }
            Expr::FnRef(b, arity) => Ok(b.function_item(*arity)),
            Expr::InstanceOf(e, t) => Ok(rt::boolean(t.matches_in(&e.eval(cx)?, Some(cx.dynx())))),
            Expr::Treat(e, t) => crate::types::treat(e.eval(cx)?, t, cx.dynx()),
            Expr::Coerce(e, t) => crate::ctx::coerce(e.eval(cx)?, t, "the value of a coerce expression", cx.dynx()),
            Expr::Cast { operand, target, optional } => {
                let v = operand.eval(cx)?;
                cx.static_ns(|ns| funcs::cast_expr(v, target, *optional, ns))
            }
            Expr::Castable { operand, target, optional } => {
                let v = operand.eval(cx)?;
                cx.static_ns(|ns| funcs::castable(v, target, *optional, ns))
            }
            Expr::CastEnum { operand, values, optional, castable } => {
                let v = operand.eval(cx)?;
                let cast = cx.static_ns(|ns| funcs::cast_expr(v, "string", *optional, ns)).and_then(|s| match s.as_slice() {
                    [Item::Atomic(xdm::AtomicValue::String(t, _))] if !values.iter().any(|v| **v == **t) => {
                        Err(XdmError::new("FORG0001", format!("\"{t}\" is not a value of the enumeration type")))
                    }
                    _ => Ok(s),
                });
                if *castable {
                    Ok(rt::boolean(cast.is_ok()))
                } else {
                    cast
                }
            }
            Expr::CastItem { operand, target, optional, castable } => {
                let v = operand.eval(cx)?;
                let cast = cx.static_ns(|ns| crate::types::cast_to_item_type(v, target, *optional, ns, cx.dynx()));
                match cast {
                    Err(e) if *castable && e.code != crate::plan::NOT_YET && !e.message.contains(crate::plan::KERNEL_LIMIT) => Ok(rt::boolean(false)),
                    Ok(_) if *castable => Ok(rt::boolean(true)),
                    r => r,
                }
            }
            Expr::MapCtor(entries, code) => funcs::map_ctor(entries, code, cx),
            Expr::SquareArray(members) => {
                let mut arr = Vec::with_capacity(members.len());
                for m in members {
                    arr.push(m.eval(cx)?);
                }
                Ok(vec![rt::array_item(arr)])
            }
            Expr::CurlyArray(e) => {
                let items = e.eval(cx)?;
                // a member, a sequence of its own, per item (cl plan-0458)
                cx.dynx().meter.ask(items.len().saturating_mul(funcs::ITEM + std::mem::size_of::<Seq<'_>>()), "array{}")?;
                Ok(vec![rt::array_item(items.into_iter().map(|i| vec![i]).collect())])
            }
            Expr::Local(i) => Ok(cx.local(*i)),
            Expr::Captured(i) => Ok(cx.frame.captured[*i].clone()),
            Expr::Global(name) => cx.dynx().global(name),
            Expr::Let(value, body) => {
                let v = value.eval(cx)?;
                cx.bind(v, || body.eval(cx))
            }
            Expr::Pipeline(value, body) => {
                let v = value.eval(cx)?;
                let item = if v.len() == 1 { v.first().cloned() } else { None };
                let inner = cx.with_focus(Focus { item, position: 1, size: 1 });
                inner.bind(v, || body.eval(&inner))
            }
            Expr::For(input, body) => {
                let mut out = Vec::new();
                // one binding for the loop, its item replaced at each
                // iteration (cl plan-0645): a sequence of one a value was an
                // allocation an iteration; the body pops what it binds
                let items = input.eval(cx)?;
                let depth = cx.frame.locals.borrow().len();
                cx.frame.locals.borrow_mut().push(Vec::with_capacity(1));
                let r = (|| {
                    for item in items {
                        {
                            let mut locals = cx.frame.locals.borrow_mut();
                            let slot = &mut locals[depth];
                            slot.clear();
                            slot.push(item);
                        }
                        body.eval_into(cx, &mut out)?;
                    }
                    Ok(())
                })();
                cx.frame.locals.borrow_mut().truncate(depth);
                r.map(|()| out)
            }
            Expr::ForOver(f) => {
                let mut out = Vec::new();
                for (first, second) in for_components(f.over, input_of(&f.input, cx)?)? {
                    let first = for_type(first, &f.ty, cx)?;
                    out.extend(cx.bind(first, || match &f.value {
                        Some(vt) => {
                            let second = for_type(second, vt, cx)?;
                            cx.bind(second, || f.body.eval(cx))
                        }
                        None => f.body.eval(cx),
                    })?);
                }
                Ok(out)
            }
            Expr::Quant { every, input, body } => {
                for item in input.eval(cx)? {
                    let holds = cx.bind(vec![item], || body.eval(cx).and_then(|v| funcs::ebv(&v)))?;
                    if holds != *every {
                        return Ok(rt::boolean(holds));
                    }
                }
                Ok(rt::boolean(*every))
            }
            Expr::InlineFn(fun) => {
                let mut captured = Vec::with_capacity(fun.captures.len());
                for c in &fun.captures {
                    captured.push(c.eval(cx)?);
                }
                let id = cx.dynx().register(Closure::Inline(std::sync::Arc::clone(fun)));
                Ok(rt::function_item(id, fun.params.len(), None, captured))
            }
            Expr::DynCall(target, args) => {
                let t = target.eval(cx)?;
                let [t] = t.as_slice() else {
                    return Err(XdmError::new("XPTY0004", format!("a dynamic call's target is {} items, not one function", t.len())));
                };
                if args.iter().any(Option::is_none) {
                    let arity = ctx::arity_of(t).ok_or_else(|| XdmError::new("XPTY0004", "a partial application's target is not a function item"))?;
                    if arity != args.len() {
                        return Err(XdmError::new("XPTY0004", format!("a function of arity {arity} partially applied to {} argument(s)", args.len())));
                    }
                    return partial(t.clone(), args, cx, |i, v| ctx::convert_fixed(t, i, v, cx));
                }
                // cl plan-0573: XQUF 3.0 §7.11, `If the function returned by
                // the PrimaryExpr is an updating function, and the dynamic
                // function invocation is not a partial function application,
                // a dynamic error is raised [err:XUDY0038]' — while the
                // facility is on (an evaluation holding a pending update
                // list); `invoke updating' calls past it
                if cx.dynx().updates.borrow().is_some() && ctx::is_updating_item(t, cx) {
                    return Err(XdmError::new("XUDY0038", "a dynamic function call of an updating function; XQUF 3.0 calls one by invoke updating"));
                }
                let mut vals = Vec::with_capacity(args.len());
                for a in args.iter().flatten() {
                    vals.push(a.eval(cx)?);
                }
                ctx::call_item(t, vals, cx)
            }
            Expr::Partial(b, args) => partial(b.function_item(args.len()).pop().expect("one item"), args, cx, |i, v| b.convert_arg(v, i, cx.dynx())),
            Expr::Xq(x) => x.eval(cx),
            Expr::Ext(x) => x.eval(cx),
        }
    }

    /// Does the value depend on the focus it is evaluated in? A simple
    /// map's right side, a filter's predicates and a path's later steps
    /// get their own focus, so they do not count.
    /// Its value appended to OUT (cl plan-0645): a constant, a variable or
    /// a variable's one-item subscript without a sequence of its own, any
    /// other expression evaluated and then appended — a for's body.
    pub(crate) fn eval_into<'d>(&self, cx: &Cx<'_, 'd>, out: &mut Seq<'d>) -> XdmResult<()> {
        if !matches!(self, Expr::Const(_) | Expr::Local(_) | Expr::Captured(_) | Expr::Filter(..)) {
            out.extend(self.eval(cx)?);
            return Ok(());
        }
        // the step `eval' takes against the host's quota (cl plan-0445)
        cx.dynx().meter.tick()?;
        match self {
            Expr::Const(c) => out.extend(c.iter().map(|f| Item::Atomic(f.thaw()))),
            Expr::Local(i) => out.extend_from_slice(&cx.frame.locals.borrow()[*i]),
            Expr::Captured(i) => out.extend_from_slice(&cx.frame.captured[*i]),
            Expr::Filter(base, preds) => match filter_variable_in(base, preds, cx, Some(out)) {
                Some(r) => out.extend(r?),
                None => out.extend(apply_preds(base.eval(cx)?, preds, cx)?),
            },
            _ => unreachable!("matched above"),
        }
        Ok(())
    }

    /// The technique: spec:doc-rust-plans#one-evaluation (implements) “Evaluate once what cannot change”.
    pub fn uses_focus(&self) -> bool {
        match self {
            Expr::ContextItem | Expr::Root | Expr::Step { .. } | Expr::DynStep { .. } | Expr::ItemStep => true,
            Expr::Const(_) | Expr::Empty | Expr::FnRef(..) => false,
            // an XQuery form is never folded and its parts were folded when
            // it was compiled: assumed to read the focus; another front end's
            // form as it says (cl plan-0645)
            Expr::Xq(_) => true,
            Expr::Ext(x) => x.uses_focus(),
            // an inline function's body has its own (absent) focus
            Expr::InlineFn(f) => f.captures.iter().any(Expr::uses_focus),
            Expr::SimpleMap(a, _) | Expr::Pipeline(a, _) => a.uses_focus(),
            Expr::Filter(a, _) => a.uses_focus(),
            Expr::Lookup(a, k) => a.uses_focus() || matches!(k, LookupKey::Expr(e) if e.uses_focus()),
            Expr::Path(steps) => steps[0].uses_focus(),
            Expr::Call(b, args) => b.uses_focus() || args.iter().any(Expr::uses_focus),
            other => other.children().iter().any(|c| c.uses_focus()),
        }
    }

    /// Can this predicate's outcome depend on the position or the size it
    /// is evaluated at (XPath 3.1 §3.3.3)? Only through a numeric value,
    /// which selects by position, or a call of fn:position or fn:last in
    /// its own focus (cl plan-0600). False is proved by shape: a value
    /// that is never numeric and reads neither; anything else may be.
    pub fn may_be_positional(&self) -> bool {
        !self.never_numeric() || self.uses_position()
    }

    /// Is the value, by its shape, never a single number? A comparison, a
    /// logical or boolean form, a path of node steps, a string or boolean
    /// constant, and a conditional of two such.
    fn never_numeric(&self) -> bool {
        use crate::funcs::F;
        match self {
            Expr::General(..) | Expr::GeneralBc(..) | Expr::GeneralRange { .. } | Expr::Value(..) | Expr::Node(..) | Expr::And(..) | Expr::Or(..) => true,
            Expr::Quant { .. } | Expr::InstanceOf(..) | Expr::Castable { .. } | Expr::Step { .. } | Expr::DynStep { .. } | Expr::Root | Expr::Empty => true,
            Expr::Path(steps) => steps.iter().all(|s| matches!(s, Expr::Root | Expr::Step { .. } | Expr::DynStep { .. })),
            Expr::Const(c) => matches!(c.as_slice(), [Frozen::Str(..) | Frozen::Untyped(_) | Frozen::Boolean(_)]),
            Expr::If(_, a, b) => a.never_numeric() && b.never_numeric(),
            Expr::Call(b, _) => matches!(b.body, F::True | F::False | F::Not | F::Boolean | F::Empty | F::Exists | F::Contains | F::StartsWith | F::EndsWith | F::Matches),
            _ => false,
        }
    }

    /// Does the value read the focus's position or size — fn:position or
    /// fn:last called, or referred to, where the focus is this one's? A
    /// filter's predicates, a path's later steps, a simple map's right side
    /// and an inline function's body have their own; an XQuery or other
    /// front end's form is assumed to.
    pub fn uses_position(&self) -> bool {
        use crate::funcs::F;
        match self {
            Expr::Call(b, args) => matches!(b.body, F::Position | F::Last) || args.iter().any(Expr::uses_position),
            Expr::FnRef(b, _) => matches!(b.body, F::Position | F::Last),
            Expr::Xq(_) => true,
            Expr::Ext(x) => x.uses_position(),
            Expr::Step { .. } | Expr::DynStep { .. } => false,
            Expr::InlineFn(f) => f.captures.iter().any(Expr::uses_position),
            Expr::SimpleMap(a, _) | Expr::Pipeline(a, _) | Expr::Filter(a, _) => a.uses_position(),
            Expr::Lookup(a, k) => a.uses_position() || matches!(k, LookupKey::Expr(e) if e.uses_position()),
            Expr::Path(steps) => steps[0].uses_position(),
            other => other.children().iter().any(|c| c.uses_position()),
        }
    }

    /// Does the value depend on the dynamic context beyond the focus (the
    /// current dateTime, the implicit timezone)? Such a value may not be
    /// folded at compile time: two evaluations may differ.
    /// Does this expression read the global variable NAME (`local' or
    /// `Q{uri}local', as the plan writes it)?
    pub fn mentions_global(&self, name: &str) -> bool {
        match self {
            Expr::Global(g) => g == name,
            other => other.children().iter().any(|c| c.mentions_global(name)),
        }
    }

    pub fn uses_dynamic(&self) -> bool {
        match self {
            Expr::Call(b, args) => b.is_dynamic() || args.iter().any(Expr::uses_dynamic),
            // variables, closures and calls through them belong to an
            // evaluation, never to the plan
            Expr::Xq(_) | Expr::Ext(_) | Expr::Local(_) | Expr::Captured(_) | Expr::Global(_) | Expr::Let(..) | Expr::For(..) | Expr::ForOver(_) | Expr::Pipeline(..) | Expr::Quant { .. } | Expr::InlineFn(_) | Expr::DynCall(..) | Expr::Partial(..) => true,
            // a cast to xs:QName reads the environment's namespaces
            Expr::Cast { target: "QName", .. } | Expr::Castable { target: "QName", .. } => true,
            // …and so may a cast to an array, map, record or choice type,
            // whose members, keys or fields it casts (cl plan-0360)
            Expr::CastItem { .. } => true,
            other => other.children().iter().any(|c| c.uses_dynamic()),
        }
    }

    /// Its operands (cl plan-0699: super::xslt::streamed reads them; only
    /// under `xslt', so a build without it has no dead code — cl plan-0724).
    #[cfg(feature = "xslt")]
    pub(crate) fn parts(&self) -> Vec<&Expr> {
        self.children()
    }

    #[cfg(feature = "xslt")]
    pub(crate) fn parts_mut(&mut self) -> Vec<&mut Expr> {
        self.children_mut()
    }

    fn children(&self) -> Vec<&Expr> {
        match self {
            Expr::Const(_) | Expr::Limit(..) | Expr::Empty | Expr::ContextItem | Expr::Root | Expr::ItemStep | Expr::FnRef(..) | Expr::Local(_) | Expr::Captured(_) | Expr::Global(_) | Expr::Xq(_) | Expr::Ext(_) => vec![],
            Expr::Let(a, b) | Expr::For(a, b) | Expr::Pipeline(a, b) | Expr::Quant { input: a, body: b, .. } => vec![a, b],
            Expr::ForOver(f) => vec![&f.input, &f.body],
            Expr::InlineFn(f) => f.captures.iter().collect(),
            Expr::DynCall(t, args) => std::iter::once(&**t).chain(args.iter().flatten()).collect(),
            Expr::Partial(_, args) => args.iter().flatten().collect(),
            Expr::Seq(v) | Expr::Path(v) | Expr::Call(_, v) | Expr::SquareArray(v) => v.iter().collect(),
            Expr::Arith(_, a, b)
            | Expr::General(_, a, b)
            | Expr::GeneralBc(_, a, b)
            | Expr::Value(_, a, b)
            | Expr::Node(_, a, b)
            | Expr::And(a, b)
            | Expr::Or(a, b)
            | Expr::Range(a, b)
            | Expr::Concat(a, b)
            | Expr::SimpleMap(a, b)
            | Expr::Union(a, b)
            | Expr::Intersect(a, b)
            | Expr::Except(a, b) => vec![a, b],
            Expr::Unary { operand, .. } | Expr::Cast { operand, .. } | Expr::Castable { operand, .. } | Expr::CastEnum { operand, .. } | Expr::CastItem { operand, .. } | Expr::Compat10(operand, _) => vec![operand],
            Expr::If(a, b, c) | Expr::GeneralRange { value: a, from: b, to: c, .. } => vec![a, b, c],
            Expr::Step { preds, .. } => preds.iter().collect(),
            Expr::DynStep { keys, preds, .. } => std::iter::once(&**keys).chain(preds.iter()).collect(),
            Expr::Filter(a, p) => std::iter::once(&**a).chain(p.iter()).collect(),
            Expr::Lookup(a, k) => match k {
                LookupKey::Expr(e) => vec![a, e],
                LookupKey::Wildcard => vec![a],
            },
            Expr::InstanceOf(a, _) | Expr::Treat(a, _) | Expr::Coerce(a, _) | Expr::CurlyArray(a) => vec![a],
            Expr::MapCtor(es, _) => es.iter().flat_map(|(k, v)| k.iter().chain([v])).collect(),
        }
    }

    fn children_mut(&mut self) -> Vec<&mut Expr> {
        match self {
            Expr::Const(_) | Expr::Limit(..) | Expr::Empty | Expr::ContextItem | Expr::Root | Expr::ItemStep | Expr::FnRef(..) | Expr::Local(_) | Expr::Captured(_) | Expr::Global(_) | Expr::Xq(_) | Expr::Ext(_) => vec![],
            Expr::Let(a, b) | Expr::For(a, b) | Expr::Pipeline(a, b) | Expr::Quant { input: a, body: b, .. } => vec![a, b],
            Expr::ForOver(f) => {
                let ForOver { input, body, .. } = &mut **f;
                vec![input, body]
            }
            // an inline function's body was folded when it was compiled;
            // its captures are expressions of this body
            Expr::InlineFn(_) => vec![],
            Expr::DynCall(t, args) => std::iter::once(&mut **t).chain(args.iter_mut().flatten()).collect(),
            Expr::Partial(_, args) => args.iter_mut().flatten().collect(),
            Expr::Seq(v) | Expr::Path(v) | Expr::Call(_, v) | Expr::SquareArray(v) => v.iter_mut().collect(),
            Expr::Arith(_, a, b)
            | Expr::General(_, a, b)
            | Expr::GeneralBc(_, a, b)
            | Expr::Value(_, a, b)
            | Expr::Node(_, a, b)
            | Expr::And(a, b)
            | Expr::Or(a, b)
            | Expr::Range(a, b)
            | Expr::Concat(a, b)
            | Expr::SimpleMap(a, b)
            | Expr::Union(a, b)
            | Expr::Intersect(a, b)
            | Expr::Except(a, b) => vec![a, b],
            Expr::Unary { operand, .. } | Expr::Cast { operand, .. } | Expr::Castable { operand, .. } | Expr::CastEnum { operand, .. } | Expr::CastItem { operand, .. } | Expr::Compat10(operand, _) => vec![operand],
            Expr::If(a, b, c) | Expr::GeneralRange { value: a, from: b, to: c, .. } => vec![a, b, c],
            Expr::Step { preds, .. } => preds.iter_mut().collect(),
            Expr::DynStep { keys, preds, .. } => std::iter::once(&mut **keys).chain(preds.iter_mut()).collect(),
            Expr::Filter(a, p) => std::iter::once(&mut **a).chain(p.iter_mut()).collect(),
            Expr::Lookup(a, k) => match k {
                LookupKey::Expr(e) => vec![a, e],
                LookupKey::Wildcard => vec![a],
            },
            Expr::InstanceOf(a, _) | Expr::Treat(a, _) | Expr::Coerce(a, _) | Expr::CurlyArray(a) => vec![a],
            Expr::MapCtor(es, _) => es.iter_mut().flat_map(|(k, v)| k.iter_mut().chain([v])).collect(),
        }
    }
}

/// Largest constant folded into a plan; a longer one (`1 to 1000000`) is
/// cheaper computed than stored.
const FOLD_LIMIT: usize = 4096;

/// The steps one fold may take (cl plan-0445): folding is compile time,
/// before any host's quota is armed, so a constant subtree that is a
/// program's whole work (`string-join((1 to 10000000) ! 'x')', 0.7 s and
/// 2.2 GB in the planner at cl plan-0445 S1) is folded only when it is
/// cheap; past this the fold is abandoned and the subtree evaluated where
/// the host's quota holds it — the same value, later.
const FOLD_STEPS: u64 = 100_000;

/// Constant folding, top down: a subtree that needs no focus and no
/// dynamic context is evaluated once, here, and replaced by its value
/// when that value is atomic and freezable. A subtree whose evaluation
/// RAISES is left as it is — the error belongs to evaluation, where the
/// spec puts it — and its children are folded instead; so is one whose
/// evaluation takes more than [`FOLD_STEPS`].
pub fn fold(e: Expr) -> Expr {
    fold_in(e, false)
}

/// [`fold`] in the static context of the language XP40 names: a folded
/// call converts its arguments, and a folded function item is typed, as
/// its evaluation would (plan-0099 S3).
pub fn fold_in(e: Expr, xp40: bool) -> Expr {
    fold_under(e, xp40, None)
}

/// [`fold_in`] under COLLATION, the default collation of the static context
/// the expression is compiled in (None the codepoint collation): a folded
/// comparison of two strings compares them in it, as its evaluation would
/// (XPath 3.1 §3.7.1, §3.7.2; cl plan-0666).
pub fn fold_under(mut e: Expr, xp40: bool, collation: Option<&str>) -> Expr {
    if !e.is_const() && !e.uses_focus() && !e.uses_dynamic() {
        if let Ok(v) = ctx::eval_bare_under(&e, Focus::absent(), xp40, FOLD_STEPS, collation) {
            if v.len() <= FOLD_LIMIT {
                let frozen: Option<Vec<Frozen>> = v.iter().map(|i| match i {
                    Item::Atomic(a) => Frozen::freeze(a),
                    _ => None,
                }).collect();
                if let Some(c) = frozen {
                    return if c.is_empty() { Expr::Empty } else { Expr::Const(c) };
                }
            }
        }
    }
    for c in e.children_mut() {
        let taken = std::mem::replace(c, Expr::Empty);
        *c = fold_under(taken, xp40, collation);
    }
    e
}

/// A partial application (XPath 3.1 §3.1.5.1): the target and the fixed
/// arguments captured, the placeholders' positions in a closure; its arity
/// the number of placeholders.
/// A partial application of TARGET: its fixed arguments evaluated and
/// CONVERTED to their parameters' types when it is made (XPath 3.1
/// §3.1.5.1: `Each argument value is converted … The remainder depends on
/// whether or not FC is a partial function application'; 4.0 spec:xpath-40#id-partial-function-application “Partial Function Application”:
/// `Explicitly supplied parameters … are evaluated and converted to the
/// required type using the rules for a static function call'), so a value
/// the parameter refuses is refused here, called or not (plan-0134 S2).
fn partial<'d>(target: Item<'d>, args: &[Option<Expr>], cx: &Cx<'_, 'd>, convert: impl Fn(usize, Seq<'d>) -> XdmResult<Seq<'d>>) -> XdmResult<Seq<'d>> {
    let mut captured = vec![vec![target]];
    for (i, a) in args.iter().enumerate() {
        if let Some(a) = a {
            captured.push(convert(i, a.eval(cx)?)?);
        }
    }
    let pattern: Vec<bool> = args.iter().map(Option::is_none).collect();
    let arity = pattern.iter().filter(|h| **h).count();
    let id = cx.dynx().register(Closure::Partial { pattern });
    Ok(rt::function_item(id, arity, None, captured))
}

/// Kind tests on an item that is not a node (used by the type rules).
pub fn kind_matches(k: &KindT, i: &Item<'_>) -> bool {
    i.as_node().is_some_and(|n| k.matches(n))
}

fn input_of<'d>(e: &Expr, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    e.eval(cx)
}

/// The COMPONENTS of a for binding's collection V over OVER, each as the
/// values it binds (range variable, value variable): for members each
/// member of each array; for keys, values and entries each entry of each
/// map, in entry order; an item that is no array (no map) is XPTY0004 —
/// the engine's EVAL::FOR-BINDING-COMPONENTS and FOR-COMPONENT-BINDINGS
/// (spec:xpath-40#id-for-expressions “For Expressions”: `the range
/// variable is bound in turn to each member of each array in the binding
/// collection, taking the arrays in order and
/// the members of each array in order'; for key / value `for each map in
/// the binding collection, taking the maps in order, the key range
/// variable (if present) is bound in turn to each key in the map (in entry
/// order), and the value range variable (if present) is bound to the
/// corresponding value'). cl plan-0366, decision 606.
pub(crate) fn for_components<'d>(over: Over, v: Seq<'d>) -> XdmResult<Vec<(Seq<'d>, Seq<'d>)>> {
    let mut out = Vec::new();
    for item in v {
        match (over, item) {
            (Over::Members, Item::Array(a)) => out.extend(a.iter().map(|m| (m.clone(), Vec::new()))),
            (Over::Members, _) => return Err(XdmError::new("XPTY0004", "for member: the binding collection holds an item that is not an array")),
            (_, Item::Map(m)) => out.extend(m.entries.iter().map(|(k, v)| {
                let k = vec![Item::Atomic(k.clone())];
                match over {
                    Over::Keys => (k, Vec::new()),
                    Over::Values => (v.clone(), Vec::new()),
                    _ => (k, v.clone()),
                }
            })),
            (o, _) => return Err(XdmError::new("XPTY0004", format!("for {}: the binding collection holds an item that is not a map", if o == Over::Values { "value" } else { "key" }))),
        }
    }
    Ok(out)
}

/// A for binding's value V under its declared type T: under 4.0 coerced
/// to it, under 3.1 it must match it, XPTY0004 (the engine's
/// EVAL::BIND-QUANTIFIED-VARIABLE).
pub(crate) fn for_type<'d>(v: Seq<'d>, t: &Option<SeqType>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    match t {
        None => Ok(v),
        Some(t) if cx.dynx().xp40.get() => crate::ctx::coerce(v, t, "a for variable", cx.dynx()),
        Some(t) if t.matches_in(&v, Some(cx.dynx())) => Ok(v),
        Some(_) => Err(XdmError::new("XPTY0004", "a for variable does not match its declared type")),
    }
}
