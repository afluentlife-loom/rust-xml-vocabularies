//! The runtime a COMPILED stylesheet calls into.
//!
//! The Lisp image compiles a stylesheet's IR to straight-line Rust that
//! navigates with [`NodeRef`], builds values as [`Seq`], writes results
//! into a [`Builder`], and calls the helpers here for the XPath rules
//! that are not worth inlining (general comparison, effective boolean
//! value, the `fn:` bodies). Everything carries the source document's
//! lifetime `'d`: the focus, every binding, every intermediate value.
//! That lifetime is the memory proof — see `tree::NodeRef`.
//!
//! Scope is the first corpus's (step 3 of the Rust arc). What a head or
//! a function needs and does not find here is added when the emitter
//! meets it, with the engine as the oracle.

use crate::builder::Builder;
use std::rc::Rc;
use crate::error::{XdmError, XdmResult};
use crate::tree::{Document, NodeKind, NodeRef, QName, Visit};
use crate::value::{format_double, AtomicValue, Int};
/// The xs:string family, as generated code names it (`rt::StrType::NmToken`).
pub use crate::value::StrType;

// The regex family (xdm/src/regex.rs), in rt:: where generated code calls it.
mod small;
pub use small::*;
mod catch;
pub use catch::*;
mod fnitem;
pub use fnitem::*;
mod acc;
pub use acc::*;
mod dates;
pub use dates::*;
mod maps;
pub use maps::*;
pub mod coerce;
pub mod records;

pub use crate::regex::{
    analyze_string, captures_cleared, captures_scope, fn_matches, fn_matches_body, fn_regex_group, fn_replace, fn_replace_body, fn_tokenize, fn_tokenize_body,
    CapturesScope, Segment,
};

/// An item over a borrowed document.
#[derive(Clone, Debug)]
pub enum Item<'d> {
    Atomic(AtomicValue),
    Node(NodeRef<'d>),
    /// A function item (XDM 3.1 §2.8.1), DEFUNCTIONALIZED: which function,
    /// as data. The compiled stylesheet's own `call_function` dispatches
    /// on its id — a Rust closure cannot be one here, since it would have
    /// to capture the transform's globals, which do not live as long as
    /// the document.
    Function(Rc<FnItem<'d>>),
    /// A map (XDM 3.1 §2.8.2), persistent.
    Map(Rc<XMap<'d>>),
    /// An array (XDM 3.1 §2.8.3), persistent.
    Array(Rc<XArray<'d>>),
}

/// A function item's identity and captured state: ID, the compiled
/// stylesheet's number for the function (a stylesheet function, a
/// built-in it names, or an inline body); ARITY; NAME, what
/// fn:function-name answers (None for an anonymous function); and
/// CAPTURED, the values it closed over — an inline function's free
/// variables, or a partial application's fixed arguments.
#[derive(Clone, Debug)]
pub struct FnItem<'d> {
    pub id: u32,
    pub arity: usize,
    pub name: Option<crate::tree::QName>,
    pub captured: Vec<Seq<'d>>,
}

/// A function item as a one-item sequence.
pub fn function_item<'d>(id: u32, arity: usize, name: Option<crate::tree::QName>, captured: Vec<Seq<'d>>) -> Seq<'d> {
    vec![Item::Function(Rc::new(FnItem { id, arity, name, captured }))]
}

/// The one function item a dynamic call's base expression must be
/// (XPath 3.1 §3.2.2): XPTY0004 when it is not exactly one, or not a
/// function; XPTY0004 too when its arity is not the number of arguments.
pub fn callee<'d>(seq: &Seq<'d>, nargs: usize) -> XdmResult<Rc<FnItem<'d>>> {
    match seq.as_slice() {
        [Item::Function(f)] => {
            if f.arity != nargs {
                return Err(XdmError::new("XPTY0004", format!("a function of arity {} is called with {nargs} argument(s)", f.arity)));
            }
            Ok(f.clone())
        }
        [_] => Err(XdmError::new("XPTY0004", "a dynamic function call's target is not a function")),
        _ => Err(XdmError::new("XPTY0004", format!("a dynamic function call's target is a sequence of {} items", seq.len()))),
    }
}

/// A sequence: materialized, in order.
pub type Seq<'d> = Vec<Item<'d>>;

/// The parameters an `xsl:apply-templates` passes (its non-tunnel
/// `xsl:with-param`s), by expanded name `Q{uri}local`: which template
/// receives them is decided at run time, so they travel with the dispatch
/// and each template rule takes the ones it declares. A built-in rule
/// passes them on (XSLT 3.0 §6.7).
pub type Params<'d> = [(&'static str, Seq<'d>)];

/// A yes/no attribute value (`terminate="{…}"`): yes / true / 1 or no /
/// false / 0 after trimming, anything else XTDE0030 — the engine's
/// %AVT-YES-NO (XSLT 3.0: the dynamic half of XTSE0020).
pub fn yes_no(value: &str, attribute: &str) -> XdmResult<bool> {
    match value.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
        "yes" | "true" | "1" => Ok(true),
        "no" | "false" | "0" => Ok(false),
        other => Err(XdmError::new("XTDE0030", format!("{attribute}=\"{other}\" is not one of yes/no/true/false/1/0"))),
    }
}

/// A secondary result document's href, claimed for this transform: two
/// result documents at one URI is XTDE1490 (XSLT 3.0 §25.1), the engine's
/// registry keyed by the href as written.
pub fn claim_href(claimed: &std::cell::RefCell<Vec<String>>, href: &str) -> XdmResult<()> {
    let mut hrefs = claimed.borrow_mut();
    if hrefs.iter().any(|h| h == href) {
        return Err(XdmError::new("XTDE1490", format!("two result documents at {href}")));
    }
    hrefs.push(href.to_string());
    Ok(())
}

// ---- xsl:for-each-group (XSLT 3.0 §14) --------------------------------

/// One group of `xsl:for-each-group`: its grouping key (one value, or a
/// composite's whole sequence; empty for starting-/ending-with) and its
/// items in population order.
pub struct Group<'d> {
    pub key: Seq<'d>,
    pub items: Seq<'d>,
}

/// A grouping key's value (XSLT 3.0 §14.1): atomized, an untypedAtomic cast to
/// xs:string.
fn grouping_value(item: &Item<'_>) -> XdmResult<AtomicValue> {
    Ok(match item.atomize()? {
        AtomicValue::UntypedAtomic(s) => AtomicValue::String(s, StrType::Str),
        other => other,
    })
}

/// Two grouping key values in one group (XSLT 3.0 §14.1: `compared using the rules
/// for the deep-equal function'): `eq` with numeric promotion, NaN equal
/// to NaN, and values that cannot be compared are simply different.
fn grouping_eq(a: &AtomicValue, b: &AtomicValue) -> bool {
    let nan = |v: &AtomicValue| matches!(v, AtomicValue::Double(x) if x.is_nan());
    if nan(a) || nan(b) {
        return nan(a) && nan(b);
    }
    compare_atomic(a, b, Cmp::Eq).unwrap_or(false)
}

/// A grouping key value's class: two values [`grouping_eq`] holds for
/// have the same class. Numbers by their value as an xs:float — `eq`
/// promotes to the less precise type, so a decimal equals the float it
/// rounds to (for-each-group-068, erratum E25: equality is not
/// transitive) and every two numbers `eq` holds for are the same float;
/// strings by their text; every other value in one class, told apart by
/// `eq` alone (a duration's subtypes compare across their names).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum GroupClass {
    Float(u32),
    NaN,
    Text(String),
    Other,
}

fn group_class(a: &AtomicValue) -> GroupClass {
    match a {
        AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) | AtomicValue::AnyUri(s) => GroupClass::Text(s.to_string()),
        a if is_numeric(a) => {
            let x = number(a) as f32;
            if x.is_nan() {
                GroupClass::NaN
            } else {
                // 0 and -0 are one value
                GroupClass::Float(if x == 0.0 { 0 } else { x.to_bits() })
            }
        }
        _ => GroupClass::Other,
    }
}

pub fn same_grouping_key(a: &[AtomicValue], b: &[AtomicValue]) -> bool {
    crate::metered::compared();
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| grouping_eq(x, y))
}

/// The key values of each item — KEY evaluated with the item as the focus,
/// its position and the population's size (XSLT 3.0 §14.1).
fn grouping_keys<'d, F>(items: &[Item<'d>], key: &F) -> XdmResult<Vec<Vec<AtomicValue>>>
where
    F: Fn(&Focus<'d>) -> XdmResult<Seq<'d>>,
{
    let size = items.len();
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let focus = Focus { item: Some(item.clone()), position: i + 1, size };
            key(&focus)?.iter().map(grouping_value).collect()
        })
        .collect()
}

fn key_seq<'d>(values: &[AtomicValue]) -> Seq<'d> {
    values.iter().cloned().map(Item::Atomic).collect()
}

/// `group-by` (XSLT 3.0 §14.1): groups in order of their key's first appearance;
/// without COMPOSITE an item joins a group for each DISTINCT value its key
/// yields (none for an empty key), with it the whole sequence is one key.
pub fn group_by<'d, F>(items: Seq<'d>, key: F, composite: bool) -> XdmResult<Vec<Group<'d>>>
where
    F: Fn(&Focus<'d>) -> XdmResult<Seq<'d>>,
{
    let keys = grouping_keys(&items, &key)?;
    let mut groups: Vec<(Vec<AtomicValue>, Seq<'d>)> = Vec::new();
    // each key's class to the groups in it, in order (cl plan-0600): a key
    // is compared with the groups of its class alone, not with every group
    // so far (XT-Speedo's map-wordmap1-1: N distinct words, N²/2 comparisons)
    let mut classes: std::collections::HashMap<Vec<GroupClass>, Vec<usize>> = std::collections::HashMap::new();
    for (item, values) in items.into_iter().zip(keys) {
        let ks: Vec<Vec<AtomicValue>> = if composite { vec![values] } else { values.into_iter().map(|v| vec![v]).collect() };
        let mut joined: Vec<usize> = Vec::new();
        for k in ks {
            let class = classes.entry(k.iter().map(group_class).collect()).or_default();
            match class.iter().copied().find(|&g| same_grouping_key(&groups[g].0, &k)) {
                Some(g) if joined.contains(&g) => {}
                Some(g) => {
                    groups[g].1.push(item.clone());
                    joined.push(g);
                }
                None => {
                    class.push(groups.len());
                    groups.push((k, vec![item.clone()]));
                    joined.push(groups.len() - 1);
                }
            }
        }
    }
    Ok(groups.into_iter().map(|(k, items)| Group { key: key_seq(&k), items }).collect())
}

/// `group-adjacent` (XSLT 3.0 §14.1): a new group wherever the key changes; without
/// COMPOSITE each item's key is exactly one value, else XTTE1100.
pub fn group_adjacent<'d, F>(items: Seq<'d>, key: F, composite: bool) -> XdmResult<Vec<Group<'d>>>
where
    F: Fn(&Focus<'d>) -> XdmResult<Seq<'d>>,
{
    let keys = grouping_keys(&items, &key)?;
    let mut groups: Vec<(Vec<AtomicValue>, Seq<'d>)> = Vec::new();
    for (item, k) in items.into_iter().zip(keys) {
        if !composite && k.len() != 1 {
            return Err(XdmError::new(
                "XTTE1100",
                "a group-adjacent key is not exactly one value (composite is not yes)",
            ));
        }
        match groups.last_mut() {
            Some((gk, g)) if same_grouping_key(gk, &k) => g.push(item),
            _ => groups.push((k, vec![item])),
        }
    }
    Ok(groups.into_iter().map(|(k, items)| Group { key: key_seq(&k), items }).collect())
}

/// `group-starting-with` (XSLT 3.0 §14.1): each item START matches begins a group;
/// items before the first such form a group of their own.
pub fn group_starting_with<'d, F>(items: Seq<'d>, start: F) -> XdmResult<Vec<Group<'d>>>
where
    F: Fn(&Item<'d>) -> XdmResult<bool>,
{
    let mut groups: Vec<Seq<'d>> = Vec::new();
    for item in items {
        if start(&item)? || groups.is_empty() {
            groups.push(vec![item]);
        } else {
            groups.last_mut().expect("a group").push(item);
        }
    }
    Ok(groups.into_iter().map(|items| Group { key: Vec::new(), items }).collect())
}

/// `group-ending-with` (XSLT 3.0 §14.1): each item END matches closes its group.
pub fn group_ending_with<'d, F>(items: Seq<'d>, end: F) -> XdmResult<Vec<Group<'d>>>
where
    F: Fn(&Item<'d>) -> XdmResult<bool>,
{
    let mut groups: Vec<Seq<'d>> = Vec::new();
    let mut open = false;
    for item in items {
        let ends = end(&item)?;
        if open {
            groups.last_mut().expect("a group").push(item);
        } else {
            groups.push(vec![item]);
        }
        open = !ends;
    }
    Ok(groups.into_iter().map(|items| Group { key: Vec::new(), items }).collect())
}

/// The parameter NAME in PARAMS, if supplied.
pub fn param<'d>(params: &Params<'d>, name: &str) -> Option<Seq<'d>> {
    params.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone())
}

impl<'d> Item<'d> {
    /// fn:string of the item — FOTY0014 for a function item (F&O 3.1
    /// §2.3), which has no string value.
    pub fn string_value(&self) -> XdmResult<String> {
        match self {
            Item::Atomic(a) => Ok(a.string_value()),
            Item::Node(n) => n.string_value_asked(),
            Item::Function(_) | Item::Map(_) | Item::Array(_) => Err(XdmError::new("FOTY0014", "a function item has no string value")),
        }
    }

    /// Atomization (XPath 3.1 §2.4.2): a node's typed value — untyped
    /// here, since no schema is in play. A function item cannot be
    /// atomized: FOTY0013.
    pub fn atomize(&self) -> XdmResult<AtomicValue> {
        match self {
            Item::Atomic(a) => Ok(a.clone()),
            // a comment's, a processing instruction's and a namespace
            // node's typed value is an xs:string (XDM 3.1 §6.6.4, §6.5.4,
            // §6.4.4); the rest are untyped
            Item::Node(n) if matches!(n.kind(), NodeKind::Comment | NodeKind::ProcessingInstruction | NodeKind::Namespace) => Ok(AtomicValue::string(&n.string_value_asked()?)),
            Item::Node(n) => Ok(AtomicValue::UntypedAtomic(n.string_value_asked()?.into())),
            Item::Function(_) | Item::Map(_) => Err(XdmError::new("FOTY0013", "a function item cannot be atomized")),
            // an array atomizes to its members' atomization (XPath 3.1
            // §2.4.2); one atomic value is what this answers, so a member
            // sequence of any other length is the caller's XPTY0004
            Item::Array(a) => {
                let mut flat = Vec::new();
                flatten_into(&[self.clone()], &mut flat);
                let _ = a;
                match flat.as_slice() {
                    [one] => one.atomize(),
                    _ => Err(XdmError::new("XPTY0004", "an array atomizes to more than one value where one is required")),
                }
            }
        }
    }

    pub fn as_node(&self) -> Option<NodeRef<'d>> {
        match self {
            Item::Node(n) => Some(*n),
            _ => None,
        }
    }
}

/// The dynamic context's focus: context item, position, size. The
/// context item may be ABSENT — a stylesheet invoked by calling a named
/// template with no source (XSLT 3.0 §2.3.4) — and reading it, or the
/// position or size, is then XPDY0002 (XPath 3.1 §2.1.2).
#[derive(Clone, Debug)]
pub struct Focus<'d> {
    pub item: Option<Item<'d>>,
    pub position: usize,
    pub size: usize,
}

impl<'d> Focus<'d> {
    pub fn of_node(node: NodeRef<'d>) -> Self {
        Focus { item: Some(Item::Node(node)), position: 1, size: 1 }
    }

    /// A focus whose context item is absent.
    pub fn absent() -> Self {
        Focus { item: None, position: 0, size: 0 }
    }

    /// The context item, or XPDY0002 when it is absent.
    pub fn context_item(&self) -> XdmResult<&Item<'d>> {
        self.item
            .as_ref()
            .ok_or_else(|| XdmError::new("XPDY0002", "the context item is absent"))
    }

    /// The context item as a singleton sequence (`.`), or XPDY0002.
    pub fn context(&self) -> XdmResult<Seq<'d>> {
        Ok(vec![self.context_item()?.clone()])
    }

    /// `fn:current()` read off this focus: the item as a singleton, or
    /// XTDE1360 when it is absent — a stylesheet function's body, where
    /// XSLT 3.0 §20.4.1 names that code rather than XPDY0002 (error-1360a).
    pub fn current(&self) -> XdmResult<Seq<'d>> {
        match self.item.as_ref() {
            Some(i) => Ok(vec![i.clone()]),
            None => Err(XdmError::new("XTDE1360", "fn:current() is evaluated when the context item is absent")),
        }
    }

    /// The context node: XPDY0002 when the context item is absent,
    /// XPTY0020 when it is not a node.
    pub fn node(&self) -> XdmResult<NodeRef<'d>> {
        self.context_item()?
            .as_node()
            .ok_or_else(|| XdmError::new("XPTY0020", "the context item is not a node"))
    }
}

// ---- constructors -----------------------------------------------------

pub fn integer<'d>(i: i64) -> Seq<'d> {
    vec![Item::Atomic(AtomicValue::Integer(i.into()))]
}

/// An xs:integer of any size.
pub fn big_integer<'d>(i: Int) -> Seq<'d> {
    vec![Item::Atomic(AtomicValue::Integer(i))]
}

pub fn double<'d>(x: f64) -> Seq<'d> {
    vec![Item::Atomic(AtomicValue::Double(x))]
}

pub fn string<'d>(s: &str) -> Seq<'d> {
    vec![Item::Atomic(AtomicValue::string(s))]
}

pub fn boolean<'d>(b: bool) -> Seq<'d> {
    vec![Item::Atomic(AtomicValue::Boolean(b))]
}

pub fn empty<'d>() -> Seq<'d> {
    Vec::new()
}

// ---- name tests and axis steps ------------------------------------------

/// A node test on a name: `*`, an unprefixed name in no namespace, or an
/// expanded name.
#[derive(Clone, Copy, Debug)]
pub enum NameTest {
    Any,
    Local(&'static str),
    Q(&'static str, &'static str),
    /// `p:*` — any local name in one namespace.
    Namespace(&'static str),
    /// `*:local` — that local name in ANY namespace, including none.
    LocalAny(&'static str),
}

impl NameTest {
    pub fn matches(&self, name: Option<&QName>) -> bool {
        match (self, name) {
            (NameTest::Any, Some(_)) => true,
            (NameTest::Local(l), Some(n)) => n.local.as_ref() == *l && n.namespace.is_none(),
            // An empty URI is NO namespace: `Q{}name` and `Q{}*` (the
            // engine spells no-namespace "", the tree spells it None).
            (NameTest::Q(ns, l), Some(n)) => {
                n.local.as_ref() == *l && n.namespace.as_deref().unwrap_or("") == *ns
            }
            (NameTest::Namespace(ns), Some(n)) => n.namespace.as_deref().unwrap_or("") == *ns,
            (NameTest::LocalAny(l), Some(n)) => n.local.as_ref() == *l,
            (_, None) => false,
        }
    }
}

/// A step's result in document order without duplicates (XPath 3.1
/// §3.3.1.1). Concatenating a step per input node keeps that order only
/// when no input node is inside another; after `descendant-or-self::node()`
/// (every `//`) they are nested, and A's second child would follow B's child
/// when B is A's first. One pass checks; only an unordered result is sorted.
pub fn in_document_order<'d>(mut out: Seq<'d>) -> Seq<'d> {
    let ordered = out.windows(2).all(|w| match (w[0].as_node(), w[1].as_node()) {
        (Some(a), Some(b)) => a.order_key() < b.order_key(),
        _ => true,
    });
    if ordered {
        return out;
    }
    out.sort_by_key(|i| i.as_node().map(|n| n.order_key()).unwrap_or((0, 0)));
    out.dedup_by(|a, b| match (a.as_node(), b.as_node()) {
        (Some(x), Some(y)) => x.is_same(&y),
        _ => false,
    });
    out
}

/// `A | B` (XPath 3.1 §3.4.2): every node of both, in document order,
/// without duplicates; an operand item that is not a node is XPTY0004 (the
/// engine's answer; SaxonJ-HE 13.0 raises the same code, statically).
pub fn union<'d>(a: &[Item<'d>], b: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let mut out: Seq<'d> = Vec::with_capacity(a.len() + b.len());
    for item in a.iter().chain(b.iter()) {
        match item {
            Item::Node(_) => out.push(item.clone()),
            Item::Atomic(_) | Item::Function(_) | Item::Map(_) | Item::Array(_) => {
                return Err(XdmError::new("XPTY0004", "an operand of `|` / union is not a sequence of nodes"))
            }
        }
    }
    // in_document_order sorts only an unordered sequence, and dedups
    // only when it sorts; a union of an ordered run with a duplicate
    // (`//a | //a`) is ordered but not unique, so sort unconditionally.
    out.sort_by_key(|i| i.as_node().map(|n| n.order_key()).unwrap_or((0, 0)));
    out.dedup_by(|x, y| match (x.as_node(), y.as_node()) {
        (Some(p), Some(q)) => p.is_same(&q),
        _ => false,
    });
    Ok(out)
}

/// The axes a path step walks (XPath 3.1 §3.3.2.1). The first six carry
/// KIND-tested steps (`text()`, `attribute::node()`, …); the rest are the
/// reverse and sibling axes, whose steps go through [`axis_step`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Child,
    Attribute,
    SelfAxis,
    Descendant,
    DescendantOrSelf,
    Parent,
    Ancestor,
    AncestorOrSelf,
    FollowingSibling,
    PrecedingSibling,
    Following,
    Preceding,
    /// An element's namespace nodes (XPath 3.1 §3.3.2.1).
    Namespace,
}

/// `AXIS::KIND()` — a path step whose test is a KIND test (XPath 3.1
/// §3.3.2.1): the axis's nodes that pass TEST, in document order without
/// duplicates. A kind test has no principal node kind: `attribute::node()`
/// is the attributes, `child::attribute()` nothing, `self::text()` the
/// context node when it is text. The engine's answers and SaxonJ-HE 13.0's
/// agree on each (2026-09-19).
pub fn kind_step<'d>(input: &[Item<'d>], axis: Axis, test: KindTest) -> XdmResult<Seq<'d>> {
    let mut out: Seq<'d> = Vec::new();
    for item in input {
        let n = node_of(item)?;
        let mut take = |c: NodeRef<'d>| {
            if test.matches(c) {
                out.push(Item::Node(c));
            }
        };
        match axis {
            Axis::Child => n.children().for_each(&mut take),
            Axis::Attribute => n.attributes().for_each(&mut take),
            Axis::SelfAxis => take(n),
            Axis::Descendant => n.descendants().into_iter().for_each(&mut take),
            Axis::DescendantOrSelf => {
                take(n);
                n.descendants().into_iter().for_each(&mut take)
            }
            Axis::Parent => {
                if let Some(p) = n.parent() {
                    take(p)
                }
            }
            other => axis_nodes(n, other).into_iter().for_each(&mut take),
        }
    }
    let mut out = in_document_order(out);
    out.dedup_by(|x, y| match (x.as_node(), y.as_node()) {
        (Some(p), Some(q)) => p.is_same(&q),
        _ => false,
    });
    Ok(out)
}

/// `E instance of TYPE` (XPath 3.1 §3.14.1): the cardinality holds and
/// every item passes the item-type test — no conversion, no atomization.
pub fn instance_of<'d, F>(seq: &[Item<'d>], card: AsCard, item: F) -> bool
where
    F: Fn(&Item<'d>) -> bool,
{
    let n = seq.len();
    let count_ok = match card {
        AsCard::ExactlyZero => n == 0,
        AsCard::ExactlyOne => n == 1,
        AsCard::ZeroOrOne => n <= 1,
        AsCard::ZeroOrMore => true,
        AsCard::OneOrMore => n >= 1,
    };
    count_ok && seq.iter().all(item)
}

/// `descendant-or-self::node()` — each input node and every descendant on
/// the child axis (never an attribute), document order, no duplicates: the
/// step every `//` abbreviates (XPath 3.1 §3.3.5).
pub fn descendant_or_self_nodes<'d>(input: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let mut out = Vec::new();
    for item in input {
        let node = node_of(item)?;
        out.push(Item::Node(node));
        out.extend(node.descendants().into_iter().map(Item::Node));
    }
    Ok(in_document_order(out))
}

/// `descendant-or-self::TEST` — the elements among them matching TEST.
pub fn descendant_or_self_step<'d>(input: &[Item<'d>], test: NameTest) -> XdmResult<Seq<'d>> {
    let all = descendant_or_self_nodes(input)?;
    Ok(all
        .into_iter()
        .filter(|i| i.as_node().map(|n| n.kind() == NodeKind::Element && test.matches(n.name())).unwrap_or(false))
        .collect())
}

/// `child::TEST` — element children matching TEST, in document order.
pub fn child_step<'d>(input: &[Item<'d>], test: NameTest) -> XdmResult<Seq<'d>> {
    let mut out = Vec::new();
    for item in input {
        let node = node_of(item)?;
        for c in node.children() {
            if c.kind() == NodeKind::Element && test.matches(c.name()) {
                out.push(Item::Node(c));
            }
        }
    }
    Ok(in_document_order(out))
}

/// `child::node()` — every child.
pub fn child_nodes<'d>(input: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let mut out = Vec::new();
    for item in input {
        for c in node_of(item)?.children() {
            out.push(Item::Node(c));
        }
    }
    Ok(in_document_order(out))
}

/// `attribute::TEST`.
pub fn attribute_step<'d>(input: &[Item<'d>], test: NameTest) -> XdmResult<Seq<'d>> {
    let mut out = Vec::new();
    for item in input {
        for a in node_of(item)?.attributes() {
            if test.matches(a.name()) {
                out.push(Item::Node(a));
            }
        }
    }
    Ok(in_document_order(out))
}

/// `self::TEST` — the element itself when it matches.
pub fn self_step<'d>(input: &[Item<'d>], test: NameTest) -> XdmResult<Seq<'d>> {
    let mut out = Vec::new();
    for item in input {
        let n = node_of(item)?;
        if n.kind() == NodeKind::Element && test.matches(n.name()) {
            out.push(Item::Node(n));
        }
    }
    Ok(in_document_order(out))
}

/// `descendant::TEST` (elements), document order, no duplicates when
/// INPUT is in document order and duplicate-free.
pub fn descendant_step<'d>(input: &[Item<'d>], test: NameTest) -> XdmResult<Seq<'d>> {
    let mut out: Seq<'d> = Vec::new();
    for item in input {
        for d in node_of(item)?.descendants() {
            if d.kind() == NodeKind::Element && test.matches(d.name()) {
                if out.last().and_then(|l| l.as_node()).map(|l| l.order_key() >= d.order_key()).unwrap_or(false) {
                    continue; // already reached through an ancestor
                }
                out.push(Item::Node(d));
            }
        }
    }
    Ok(in_document_order(out))
}

/// `parent::TEST` — the parents that are elements matching TEST. The first
/// printer sent every parent step to [`parent_step`] and dropped the test,
/// so `parent::foo` answered any parent (axes-025, path-006: `//child1
/// [parent::element1]` kept children of other elements).
pub fn parent_step_named<'d>(input: &[Item<'d>], test: NameTest) -> XdmResult<Seq<'d>> {
    Ok(parent_step(input)?
        .into_iter()
        .filter(|i| i.as_node().map(|n| n.kind() == NodeKind::Element && test.matches(n.name())).unwrap_or(false))
        .collect())
}

/// `parent::node()`.
pub fn parent_step<'d>(input: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let mut out: Seq<'d> = Vec::new();
    for item in input {
        if let Some(p) = node_of(item)?.parent() {
            if !out.last().and_then(|l| l.as_node()).map(|l| l.is_same(&p)).unwrap_or(false) {
                out.push(Item::Node(p));
            }
        }
    }
    Ok(in_document_order(out))
}

/// N's nodes on AXIS, one of the reverse and sibling axes, in AXIS ORDER
/// (XPath 3.1 §3.3.2.1): nearest first on a REVERSE axis (ancestor,
/// ancestor-or-self, preceding, preceding-sibling), document order on a
/// forward one. No axis but ancestor-or-self reaches an attribute node, and
/// an attribute has no siblings; its FOLLOWING nodes begin with its
/// element's children (they come after it in document order and are not its
/// descendants), and its PRECEDING nodes exclude that element, an ancestor.
pub fn axis_nodes<'d>(n: NodeRef<'d>, axis: Axis) -> Vec<NodeRef<'d>> {
    fn siblings<'d>(n: NodeRef<'d>) -> (Vec<NodeRef<'d>>, Vec<NodeRef<'d>>) {
        if matches!(n.kind(), NodeKind::Attribute | NodeKind::Namespace) {
            return (Vec::new(), Vec::new());
        }
        let Some(p) = n.parent() else { return (Vec::new(), Vec::new()) };
        let all: Vec<NodeRef<'d>> = p.children().collect();
        match all.iter().position(|c| c.is_same(&n)) {
            // before: nearest first; after: document order
            Some(i) => (all[..i].iter().rev().copied().collect(), all[i + 1..].to_vec()),
            None => (Vec::new(), Vec::new()),
        }
    }
    let mut out = Vec::new();
    match axis {
        Axis::Ancestor | Axis::AncestorOrSelf => {
            if axis == Axis::AncestorOrSelf {
                out.push(n);
            }
            let mut top = n;
            while let Some(p) = top.parent() {
                out.push(p);
                top = p;
            }
        }
        Axis::FollowingSibling => out = siblings(n).1,
        Axis::PrecedingSibling => out = siblings(n).0,
        Axis::Namespace => out = n.namespaces(),
        Axis::Following => {
            let mut cur = n;
            if n.kind() == NodeKind::Attribute {
                if let Some(owner) = n.parent() {
                    for c in owner.children() {
                        out.push(c);
                        out.extend(c.descendants());
                    }
                    cur = owner;
                }
            }
            loop {
                for s in siblings(cur).1 {
                    out.push(s);
                    out.extend(s.descendants());
                }
                match cur.parent() {
                    Some(p) => cur = p,
                    None => break,
                }
            }
        }
        Axis::Preceding => {
            let mut cur = if n.kind() == NodeKind::Attribute { n.parent().unwrap_or(n) } else { n };
            loop {
                for s in siblings(cur).0 {
                    let mut sub = vec![s];
                    sub.extend(s.descendants());
                    out.extend(sub.into_iter().rev());
                }
                match cur.parent() {
                    Some(p) => cur = p,
                    None => break,
                }
            }
        }
        Axis::Child => out = n.children().collect(),
        Axis::Attribute => out = n.attributes().collect(),
        Axis::SelfAxis => out.push(n),
        Axis::Descendant => out = n.descendants(),
        Axis::DescendantOrSelf => {
            out.push(n);
            out.extend(n.descendants());
        }
        Axis::Parent => out.extend(n.parent()),
    }
    out
}

/// `AXIS::TEST` on a reverse or sibling axis: every input node's axis
/// nodes passing TEST. A name test selects ELEMENTS (their principal node
/// kind, XPath 3.1 §3.3.2.1); a kind test, whatever it names. The result is in
/// document order without duplicates — or, with AXIS_ORDER, one input
/// node's nodes in AXIS order, which is what a PREDICATE on the step counts
/// positions in (`ancestor::*[1]` is the parent; the printer asks for it
/// inside `per_node`, which restores document order afterwards).
pub fn axis_step<'d>(input: &[Item<'d>], axis: Axis, test: StepTest, axis_order: bool) -> XdmResult<Seq<'d>> {
    let mut out: Seq<'d> = Vec::new();
    for item in input {
        for c in axis_nodes(node_of(item)?, axis) {
            let pass = match test {
                StepTest::Name(t) => c.kind() == NodeKind::Element && t.matches(c.name()),
                StepTest::Kind(k) => k.matches(c),
            };
            if pass {
                out.push(Item::Node(c));
            }
        }
    }
    if axis_order {
        return Ok(out);
    }
    out.sort_by_key(|i| i.as_node().map(|n| n.order_key()).unwrap_or((0, 0)));
    out.dedup_by(|a, b| match (a.as_node(), b.as_node()) {
        (Some(x), Some(y)) => x.is_same(&y),
        _ => false,
    });
    Ok(out)
}

/// A predicated axis step, once per context node: STEP sees a
/// singleton input and applies the axis and its predicates to it, so a
/// positional predicate counts within that node's own step result
/// (XPath 3.1 §3.3.2). Forward axes over document-ordered input keep
/// document order by construction.
pub fn per_node<'d, F>(input: Seq<'d>, step: F) -> XdmResult<Seq<'d>>
where
    F: Fn(Seq<'d>) -> XdmResult<Seq<'d>>,
{
    let mut out: Seq<'d> = Vec::new();
    for item in input {
        out.extend(step(vec![item])?);
    }
    Ok(in_document_order(out))
}

/// A non-axis step of a path (`a/name()`, `$x/f(.)`): STEP evaluated
/// once per input item as the focus. All nodes: document order, no
/// duplicates; all atomic values: in evaluation order; a mixture is
/// XPTY0018 (XPath 3.1 §3.3.1.1).
pub fn path_expr_step<'d, F>(input: Seq<'d>, step: F) -> XdmResult<Seq<'d>>
where
    F: Fn(&Focus<'d>) -> XdmResult<Seq<'d>>,
{
    let size = input.len();
    let mut out: Seq<'d> = Vec::new();
    for (i, item) in input.into_iter().enumerate() {
        let focus = Focus { item: Some(item), position: i + 1, size };
        out.extend(step(&focus)?);
    }
    let nodes = out.iter().filter(|i| i.as_node().is_some()).count();
    if nodes == 0 {
        return Ok(out);
    }
    if nodes != out.len() {
        return Err(XdmError::new("XPTY0018", "a path step mixes nodes and atomic values"));
    }
    out.sort_by_key(|i| i.as_node().map(|n| n.order_key()).unwrap_or((0, 0)));
    out.dedup_by(|a, b| match (a.as_node(), b.as_node()) {
        (Some(x), Some(y)) => x.is_same(&y),
        _ => false,
    });
    Ok(out)
}

fn node_of<'d>(item: &Item<'d>) -> XdmResult<NodeRef<'d>> {
    item.as_node()
        .ok_or_else(|| XdmError::new("XPTY0019", "a path step was applied to an atomic value"))
}

/// A predicate over INPUT: PRED sees each item as the focus, with its
/// position and the input's size; a numeric predicate value selects by
/// position, anything else by effective boolean value (XPath 3.1 §3.3.3).
pub fn filter<'d, F>(input: Seq<'d>, pred: F) -> XdmResult<Seq<'d>>
where
    F: Fn(&Focus<'d>) -> XdmResult<Seq<'d>>,
{
    let size = input.len();
    let mut out = Vec::new();
    for (i, item) in input.into_iter().enumerate() {
        let focus = Focus { item: Some(item), position: i + 1, size };
        let value = pred(&focus)?;
        if predicate_holds(&value, &focus)? {
            out.extend(focus.item);
        }
    }
    Ok(out)
}

pub fn predicate_holds<'d>(value: &[Item<'d>], focus: &Focus<'d>) -> XdmResult<bool> {
    if let [Item::Atomic(a)] = value {
        match a {
            AtomicValue::Integer(i) => return Ok(i.to_i64() == Some(focus.position as i64)),
            AtomicValue::Double(x) => return Ok(*x == focus.position as f64),
            AtomicValue::Float(x) => return Ok(*x as f64 == focus.position as f64),
            AtomicValue::Decimal(d) => {
                return Ok(d.clone().normalized() == crate::value::Decimal::from_integer(focus.position as i64))
            }
            _ => {}
        }
    }
    ebv(value)
}

// ---- the boolean and string rules ---------------------------------------

/// Effective boolean value, XPath 3.1 §2.4.3.
pub fn ebv(seq: &[Item<'_>]) -> XdmResult<bool> {
    match seq {
        [] => Ok(false),
        [Item::Node(_), ..] => Ok(true),
        [Item::Atomic(a)] => Ok(match a {
            AtomicValue::Boolean(b) => *b,
            AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) => !s.is_empty(),
            AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _) => !i.is_zero(),
            AtomicValue::Decimal(d) => !d.is_zero(),
            AtomicValue::Double(x) => !(x.is_nan() || *x == 0.0),
            AtomicValue::Float(x) => !(x.is_nan() || *x == 0.0),
            // A date, a time or a dateTime has no effective boolean value
            // (XPath 3.1 §2.4.3 lists the types that do).
            AtomicValue::AnyUri(s) => !s.is_empty(),
            AtomicValue::Date(_) | AtomicValue::Time(_) | AtomicValue::DateTime(_) | AtomicValue::QName(_) | AtomicValue::Duration(_)
            | AtomicValue::HexBinary(_) | AtomicValue::Base64Binary(_) | AtomicValue::G(..) => {
                return Err(XdmError::new(
                    "FORG0006",
                    "effective boolean value of a date, time or QName",
                ))
            }
        }),
        _ => Err(XdmError::new(
            "FORG0006",
            "effective boolean value of a sequence of more than one atomic value",
        )),
    }
}

pub fn string_join(seq: &[Item<'_>], sep: &str) -> XdmResult<String> {
    let mut out = String::new();
    for (i, item) in seq.iter().enumerate() {
        if i > 0 {
            out.push_str(sep);
        }
        out.push_str(&item.string_value()?);
    }
    Ok(out)
}

/// The string an attribute value template's `{…}` contributes: the
/// items' string values joined with a space (XSLT 3.0 §5.6.2).
pub fn avt_string(seq: &[Item<'_>]) -> XdmResult<String> {
    simple_content(seq, " ")
}

/// XSLT 3.0 §5.7.2 Constructing Simple Content, the string a text node,
/// attribute or value template gets from SEQ: zero-length text nodes are
/// discarded, ADJACENT TEXT NODES ARE MERGED into one, and only then is the
/// sequence atomized and joined with SEP — so "separators are never
/// inserted between adjacent text nodes" (the spec's own words). An empty
/// STRING item is kept (select-2303: `('a', '', 'b', $zero-length-text)`
/// separated by `|` is `a||b`). Arbitrated 2026-09-18: the engine and
/// SaxonJ-HE 13.0 agree, `$t, 'z', $t` over two text nodes each is
/// `ab,z,ab` with separator `,`.
pub fn simple_content(seq: &[Item<'_>], sep: &str) -> XdmResult<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut in_text = false;
    for item in seq {
        match item.as_node() {
            Some(n) if n.kind() == NodeKind::Text => {
                let v = n.value().unwrap_or("");
                if v.is_empty() {
                    continue;
                }
                if in_text {
                    parts.last_mut().expect("a text run").push_str(v);
                } else {
                    parts.push(v.to_string());
                    in_text = true;
                }
            }
            // every other item ATOMIZED (the rule's step 3), so a function
            // item is FOTY0013, not fn:string's FOTY0014 — which a
            // catch naming FOTY0013 tells apart (XSLT30TS si-attribute-058,
            // step 47; the engine raises FOTY0013)
            _ => {
                parts.push(item.atomize()?.string_value());
                in_text = false;
            }
        }
    }
    Ok(parts.join(sep))
}

/// `xs:double(A)` for arithmetic and comparison: numbers as they are,
/// strings and untyped by the double lexical rules, NaN when not numeric.
pub fn number(a: &AtomicValue) -> f64 {
    match a {
        AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _) => i.to_f64(),
        AtomicValue::Double(x) => *x,
        AtomicValue::Float(x) => *x as f64,
        AtomicValue::Decimal(d) => d.to_f64(),
        AtomicValue::Boolean(b) => if *b { 1.0 } else { 0.0 },
        AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) => parse_double(s),
        // Not numeric: the comparison and arithmetic that ask get NaN, which
        // their own type rules then refuse.
        AtomicValue::Date(_) | AtomicValue::Time(_) | AtomicValue::DateTime(_) | AtomicValue::QName(_) | AtomicValue::Duration(_)
        | AtomicValue::AnyUri(_) | AtomicValue::HexBinary(_) | AtomicValue::Base64Binary(_) | AtomicValue::G(..) => f64::NAN,
    }
}

fn parse_double(s: &str) -> f64 {
    let t = s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
    match t {
        "INF" | "+INF" => f64::INFINITY,
        "-INF" => f64::NEG_INFINITY,
        "NaN" => f64::NAN,
        _ => t.parse::<f64>().unwrap_or(f64::NAN),
    }
}

fn is_numeric(a: &AtomicValue) -> bool {
    matches!(a, AtomicValue::Integer(_) | AtomicValue::Double(_) | AtomicValue::Decimal(_) | AtomicValue::Float(_))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl Cmp {
    fn holds(self, ord: std::cmp::Ordering) -> bool {
        use std::cmp::Ordering::*;
        match self {
            Cmp::Eq => ord == Equal,
            Cmp::Ne => ord != Equal,
            Cmp::Lt => ord == Less,
            Cmp::Le => ord != Greater,
            Cmp::Gt => ord == Greater,
            Cmp::Ge => ord != Less,
        }
    }
}

/// Value comparison of two atomic values (XPath 3.1 §3.7.1), with the
/// untypedAtomic casting rules of general comparison already applied by
/// the caller.
fn cmp_f64(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
}

fn compare_atomic(a: &AtomicValue, b: &AtomicValue, op: Cmp) -> XdmResult<bool> {
    compare_atomic_in(a, b, op, None)
}

/// [`compare_atomic`] with two strings compared in the collation COLL
/// (the default collation of XPath 3.1 §2.1.1's static context, `the
/// collation to be used by functions and operators for comparing and
/// ordering values of type xs:string and xs:anyURI'; cl plan-0666), None
/// the codepoint collation.
fn compare_atomic_in(a: &AtomicValue, b: &AtomicValue, op: Cmp, coll: Option<&crate::collation::Collation>) -> XdmResult<bool> {
    use AtomicValue::*;
    match (a, b) {
        (Boolean(x), Boolean(y)) => Ok(op.holds(x.cmp(y))),
        (x, y) if is_numeric(x) && is_numeric(y) => {
            if let (Integer(i), Integer(j)) = (x, y) {
                return Ok(op.holds(i.cmp(j)));
            }
            // decimals and integers exactly, at a common scale (two
            // decimals 1.2 and 1.2000000000000001 are two values, which
            // their doubles are not: fn-distinct-values-mixed-args-010)
            let exact = |v: &AtomicValue| match v {
                Integer(i) => Some((i.clone(), 0u32)),
                Decimal(d) => Some((d.unscaled.clone(), d.scale)),
                _ => None,
            };
            if let (Some((a, sa)), Some((b, sb))) = (exact(x), exact(y)) {
                let s = sa.max(sb);
                let up = |n: &Int, k: u32| n.mul(&Int::pow10(s - k));
                return Ok(op.holds(up(&a, sa).cmp(&up(&b, sb))));
            }
            // a float and a decimal or integer compare as floats: the other
            // is promoted to xs:float, not both to xs:double
            // (K-SeqExprCast-81: xs:float(3.1) eq 3.1)
            if matches!((x, y), (Float(_), Float(_) | Integer(_) | Decimal(_)) | (Integer(_) | Decimal(_), Float(_))) {
                let (p, q) = (number(x) as f32, number(y) as f32);
                if p.is_nan() || q.is_nan() {
                    return Ok(op == Cmp::Ne);
                }
                return Ok(op.holds(p.partial_cmp(&q).expect("no NaN here")));
            }
            let (p, q) = (number(x), number(y));
            if p.is_nan() || q.is_nan() {
                return Ok(op == Cmp::Ne);
            }
            Ok(op.holds(p.partial_cmp(&q).expect("no NaN here")))
        }
        (String(x, _) | AnyUri(x), String(y, _) | AnyUri(y)) | (UntypedAtomic(x), UntypedAtomic(y)) | (String(x, _) | AnyUri(x), UntypedAtomic(y)) | (UntypedAtomic(x), String(y, _) | AnyUri(y)) => {
            Ok(op.holds(match coll {
                Some(c) => crate::collation::compare(x, y, c),
                None => x.as_ref().cmp(y.as_ref()),
            }))
        }
        // One timeline, the implicit timezone (UTC) applied to a value that
        // carries none (F&O 3.1 §9.4): `13:45:00` equals `13:45:00Z`. Only LIKE
        // types compare — a date against a time is XPTY0004 below, as the
        // engine answers.
        (Date(x), Date(y)) => Ok(op.holds(cmp_f64(x.timeline_seconds(true), y.timeline_seconds(true)))),
        (Time(x), Time(y)) => Ok(op.holds(cmp_f64(x.timeline_seconds(false), y.timeline_seconds(false)))),
        (DateTime(x), DateTime(y)) => Ok(op.holds(cmp_f64(x.timeline_seconds(true), y.timeline_seconds(true)))),
        // A QName has EQUALITY but no ORDER (F&O 3.1 §10.2; the engine answers
        // XPTY0004 for `xs:QName('a') lt xs:QName('b')`), and equality is of
        // the EXPANDED name — the prefix is not part of the value.
        // The Gregorian fragments: equality of one kind, no order (F&O 3.1
        // §9.4.10-14).
        (G(k, x), G(l, y)) if k == l => match op {
            Cmp::Eq => Ok(crate::gregorian::equal(x, y)),
            Cmp::Ne => Ok(!crate::gregorian::equal(x, y)),
            _ => Err(XdmError::new("XPTY0004", format!("no order is defined on {}", k.type_name()))),
        },
        // Octets, of one binary type (F&O 3.1 §11.1, op:hexBinary-equal and
        // -less-than).
        (HexBinary(x), HexBinary(y)) | (Base64Binary(x), Base64Binary(y)) => Ok(op.holds(x.as_ref().cmp(y.as_ref()))),
        // Durations (F&O 3.1 §8.2): equality across the subtypes, order
        // within dayTimeDuration or yearMonthDuration only.
        (Duration(x), Duration(y)) => match op {
            Cmp::Eq => Ok(crate::duration::duration_equal(x, y)),
            Cmp::Ne => Ok(!crate::duration::duration_equal(x, y)),
            _ => Ok(op.holds(crate::duration::duration_order(x, y)?)),
        },
        (QName(x), QName(y)) => match op {
            Cmp::Eq => Ok(x.same_expanded(y)),
            Cmp::Ne => Ok(!x.same_expanded(y)),
            _ => Err(XdmError::new("XPTY0004", "no order is defined between two xs:QName values")),
        },
        _ => Err(XdmError::new(
            "XPTY0004",
            format!("cannot compare {} with {}", a.type_name(), b.type_name()),
        )),
    }
}

/// Value comparison of two atomic values under XPath 4.0 (XPath 4.0
/// spec:xpath-40#id-value-comparisons “Value Comparisons”, the engine's CK:COMPARE-OPERANDS under :4.0; cl plan-0341,
/// decision 549): a decimal or integer against a float or double compares
/// EXACTLY — `the double is converted to a decimal without loss of
/// precision', not the decimal widened — so comparison is transitive and
/// `0.1e0 eq 0.1` is false. Every other pair, and a NaN or an infinity
/// (which have no decimal value and which 3.1's widening already decides),
/// as [`compare_atomic`]: 4.0 changed no other rung.
fn compare_atomic_40(a: &AtomicValue, b: &AtomicValue, op: Cmp) -> XdmResult<bool> {
    compare_atomic_40_in(a, b, op, None)
}

/// [`compare_atomic_40`] with two strings in the collation COLL (cl
/// plan-0666).
fn compare_atomic_40_in(a: &AtomicValue, b: &AtomicValue, op: Cmp, coll: Option<&crate::collation::Collation>) -> XdmResult<bool> {
    use crate::value::Decimal;
    let dec = |v: &AtomicValue| match v {
        AtomicValue::Integer(i) => Some(Decimal::from_int(i)),
        AtomicValue::Decimal(d) => Some(d.clone()),
        _ => None,
    };
    let bin = |v: &AtomicValue| match v {
        AtomicValue::Double(x) => Decimal::from_f64_exact(*x),
        AtomicValue::Float(x) => Decimal::from_f64_exact(*x as f64),
        _ => None,
    };
    let pair = match (dec(a), bin(b)) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => bin(a).zip(dec(b)),
    };
    let Some((x, y)) = pair else { return compare_atomic_in(a, b, op, coll) };
    let s = x.scale.max(y.scale);
    let up = |d: &Decimal| d.unscaled.mul(&Int::pow10(s - d.scale));
    Ok(op.holds(up(&x).cmp(&up(&y))))
}

/// fn:distinct-values' equality under XPath 4.0 ([`distinct_equal`]), a
/// decimal or integer against a float or double compared exactly
/// ([`compare_atomic_40`], the engine's 4.0 rule; `xs:decimal('1.2')` and
/// `xs:double('1.2')` are two values): the equality of F&O 4.0's
/// fn:all-equal, fn:all-different and fn:duplicate-values (cl plan-0346 G6),
/// and of fn:distinct-values under 4.0 (cl plan-0505). An xs:hexBinary and an
/// xs:base64Binary compare by their octets: spec:fn-40#func-distinct-values “fn:distinct-values” makes the two
/// types `mutually comparable', where 3.1's eq compares neither with the
/// other (decision 823).
pub fn distinct_equal_40(a: &AtomicValue, b: &AtomicValue) -> bool {
    if let (AtomicValue::HexBinary(p) | AtomicValue::Base64Binary(p), AtomicValue::HexBinary(q) | AtomicValue::Base64Binary(q)) = (a, b) {
        return p == q;
    }
    let (a, b) = (a.clone().primitive(), b.clone().primitive());
    let dec = |v: &AtomicValue| matches!(v, AtomicValue::Integer(_) | AtomicValue::Decimal(_));
    let bin = |v: &AtomicValue| matches!(v, AtomicValue::Double(_) | AtomicValue::Float(_));
    if (dec(&a) && bin(&b)) || (bin(&a) && dec(&b)) {
        compare_atomic_40(&a, &b, Cmp::Eq).unwrap_or(false)
    } else {
        distinct_equal(&a, &b)
    }
}

/// The static namespace context of ONE expression (XPath 3.1 §2.1.1): its
/// statically known namespaces and its default element/type namespace —
/// what a cast from xs:string or xs:untypedAtomic to xs:QName resolves a
/// lexical QName against (F&O 3.1 §18.2). A compiled transform has no
/// static context at run time, so the printer emits one `static` per
/// distinct set and passes it wherever such a cast can happen: general
/// comparison (XPath 3.1 §3.7.2 casts an untyped operand to the other operand's
/// type) and the xs:QName constructor. The three xsl:when of XSLT30TS
/// choose-0106 each bind `my` differently, so `$u = $q` has three answers
/// in one stylesheet — why the context is per EXPRESSION, not per crate.
pub struct StaticNs<'a> {
    /// prefix → URI; the `xml` prefix is bound whether listed or not.
    /// Borrowed: a compiled stylesheet's are `static` (their lifetime
    /// elided to 'static), an evaluator's may be its static context's.
    pub bindings: &'a [(&'a str, &'a str)],
    /// [xsl:]xpath-default-namespace (XSLT 3.0 §5.1.2), None for none.
    pub default_element: Option<&'a str>,
}

/// No prefix but `xml`, no default namespace: the context of an
/// expression that declares nothing.
pub const NO_NAMESPACES: StaticNs = StaticNs { bindings: &[], default_element: None };

impl StaticNs<'_> {
    /// Cast the lexical QName LEXICAL to xs:QName (F&O 3.1 §18.2, §19.2):
    /// white space collapsed; FORG0001 unless `prefix:local` or `local` (a
    /// `Q{uri}local` is not in xs:QName's lexical space — SaxonJ-HE 13.0
    /// agrees); FONS0004 for a prefix the context does not bind; no prefix
    /// takes the default element/type namespace (QT3 K2-SeqExprCast-201).
    pub fn cast_qname(&self, lexical: &str) -> XdmResult<QName> {
        let lex = lexical.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
        let (prefix, local) = match lex.split_once(':') {
            Some((p, l)) => (Some(p), l),
            None => (None, lex),
        };
        if !is_ncname(local) || prefix.is_some_and(|p| !is_ncname(p)) {
            return Err(XdmError::new("FORG0001", format!("\"{lex}\" is not a lexical QName")));
        }
        let uri = match prefix {
            None => self.default_element,
            Some("xml") => Some("http://www.w3.org/XML/1998/namespace"),
            Some(p) => match self.bindings.iter().find(|(bp, _)| *bp == p) {
                Some((_, uri)) => Some(*uri),
                None => {
                    return Err(XdmError::new(
                        "FONS0004",
                        format!("the prefix `{p}` of \"{lex}\" is not bound in the static context"),
                    ))
                }
            },
        };
        Ok(QName::new(uri, prefix, local))
    }
}

/// `xs:QName(value)` — the constructor (F&O 3.1 §18.2): the operand
/// atomized, empty staying empty, more than one item XPTY0004; a QName
/// is itself, a string or untypedAtomic is cast against NS, and any other
/// type does not cast to xs:QName (XPTY0004, F&O 3.1 §19.1's table).
pub fn cast_qname<'d>(seq: &[Item<'_>], ns: &StaticNs<'_>) -> XdmResult<Seq<'d>> {
    let atomized: Vec<AtomicValue> = seq.iter().map(|i| i.atomize()).collect::<XdmResult<_>>()?;
    let q = match atomized.as_slice() {
        [] => return Ok(Vec::new()),
        [AtomicValue::QName(q)] => q.clone(),
        [AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s)] => ns.cast_qname(s)?,
        [v] => return Err(XdmError::new("XPTY0004", format!("an {} does not cast to xs:QName", v.type_name()))),
        _ => return Err(XdmError::new("XPTY0004", "a constructor takes at most one item")),
    };
    Ok(vec![Item::Atomic(AtomicValue::QName(q))])
}

/// A general comparison's name in a quota's refusal (cl plan-0469).
pub const GENERAL_COMPARISON: &str = "a general comparison";

/// General comparison (XPath 3.1 §3.7.2): existential over the atomized
/// operands; an untypedAtomic is cast to the other operand's type, or to
/// string when both are untyped — to xs:QName against NS, the
/// expression's static namespace context.
pub fn general_compare(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, ns: &StaticNs<'_>) -> XdmResult<bool> {
    general_compare_in(a, b, op, ns, None)
}

/// [`general_compare`] with each pair of strings compared in the collation
/// COLL — the default collation in force (XPath 3.1 §3.7.2 with §2.1.1's
/// default collation; cl plan-0666), None the codepoint collation. The
/// extremes compare numbers only.
pub fn general_compare_in(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, ns: &StaticNs<'_>, coll: Option<&crate::collation::Collation>) -> XdmResult<bool> {
    if let Some(holds) = by_extremes(a, b, op) {
        return Ok(holds);
    }
    for x in a {
        // each item's comparisons with the other operand against the
        // deadline (cl plan-0469, decision 752: they are quadratic)
        crate::metered::due_n(b.len().max(1), GENERAL_COMPARISON)?;
        let x = x.atomize()?;
        for y in b {
            let y = y.atomize()?;
            let (p, q) = cast_pair(&x, &y, ns)?;
            if compare_atomic_in(&p, &q, op, coll)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// An ordered general comparison of two sequences of more than one item
/// each, decided by their extremes (cl plan-0645, decision 1116; the
/// functional description's section 5(c)): `A < B' holds, existentially
/// (XPath 3.1 §3.7.2), exactly when A's least value is below B's greatest
/// — for every pair compared one way. That is so when every item of both
/// atomizes to an xs:integer (compared exactly), or when every pair would
/// compare as doubles: xs:integer, xs:double and xs:untypedAtomic values,
/// no integer against an integer and no untypedAtomic against an
/// untypedAtomic (a string comparison), each untypedAtomic cast to
/// xs:double as [`cast_pair`] casts it and a NaN, which no comparison
/// holds for, left out. None — the pairs compared one by one — for any
/// other shape, an = or !=, or a cast that fails (the pairwise comparison
/// then raises, or not, as it would).
fn by_extremes(a: &[Item<'_>], b: &[Item<'_>], op: Cmp) -> Option<bool> {
    if a.len() < 2 || b.len() < 2 || matches!(op, Cmp::Eq | Cmp::Ne) {
        return None;
    }
    enum V {
        I(Int),
        D(f64),
        U(Rc<str>),
    }
    let side = |s: &[Item<'_>]| -> Option<Vec<V>> {
        s.iter()
            .map(|i| match i.atomize().ok()? {
                AtomicValue::Integer(n) => Some(V::I(n)),
                AtomicValue::Double(d) => Some(V::D(d)),
                AtomicValue::UntypedAtomic(u) => Some(V::U(u)),
                _ => None,
            })
            .collect()
    };
    let (xs, ys) = (side(a)?, side(b)?);
    let holds = |lo_a: std::cmp::Ordering, hi_a: std::cmp::Ordering| match op {
        // lo_a: A's least against B's greatest; hi_a: A's greatest against B's least
        Cmp::Lt => lo_a.is_lt(),
        Cmp::Le => lo_a.is_le(),
        Cmp::Gt => hi_a.is_gt(),
        _ => hi_a.is_ge(),
    };
    let ints = |v: &[V]| -> Option<(Int, Int)> {
        let mut it = v.iter().map(|x| match x {
            V::I(n) => Some(n),
            _ => None,
        });
        let first = it.next()??;
        let (mut lo, mut hi) = (first, first);
        for n in it {
            let n = n?;
            if n < lo {
                lo = n;
            }
            if n > hi {
                hi = n;
            }
        }
        Some((lo.clone(), hi.clone()))
    };
    if let (Some((alo, ahi)), Some((blo, bhi))) = (ints(&xs), ints(&ys)) {
        return Some(holds(alo.cmp(&bhi), ahi.cmp(&blo)));
    }
    let any = |v: &[V], f: fn(&V) -> bool| v.iter().any(f);
    let int = |v: &V| matches!(v, V::I(_));
    let untyped = |v: &V| matches!(v, V::U(_));
    if (any(&xs, int) && any(&ys, int)) || (any(&xs, untyped) && any(&ys, untyped)) {
        return None;
    }
    let doubles = |v: &[V]| -> Option<Option<(f64, f64)>> {
        let mut range: Option<(f64, f64)> = None;
        for x in v {
            let d = match x {
                V::I(n) => number(&AtomicValue::Integer(n.clone())),
                V::D(d) => *d,
                V::U(s) => untyped_to_double(s).ok()?,
            };
            if d.is_nan() {
                continue;
            }
            range = Some(match range {
                None => (d, d),
                Some((lo, hi)) => (lo.min(d), hi.max(d)),
            });
        }
        Some(range)
    };
    let (ra, rb) = (doubles(&xs)?, doubles(&ys)?);
    let (Some((alo, ahi)), Some((blo, bhi))) = (ra, rb) else { return Some(false) };
    let cmp = |p: f64, q: f64| p.partial_cmp(&q).expect("no NaN here");
    Some(holds(cmp(alo, bhi), cmp(ahi, blo)))
}

/// General comparison under XPath 4.0 (spec:xpath-40#id-general-comparisons “General Comparisons”; cl plan-0341):
/// [`general_compare`] with 4.0's two changes — an untypedAtomic against a
/// numeric is cast to that numeric's primitive base type
/// ([`untyped_for_numeric_40`]), and each pair compares as
/// [`compare_atomic_40`].
pub fn general_compare_40(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, ns: &StaticNs<'_>) -> XdmResult<bool> {
    general_compare_40_in(a, b, op, ns, None)
}

/// [`general_compare_40`] with two strings in the collation COLL (cl
/// plan-0666).
pub fn general_compare_40_in(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, ns: &StaticNs<'_>, coll: Option<&crate::collation::Collation>) -> XdmResult<bool> {
    for x in a {
        crate::metered::due_n(b.len().max(1), GENERAL_COMPARISON)?;
        let x = x.atomize()?;
        for y in b {
            let y = y.atomize()?;
            let (p, q) = match (&x, &y) {
                (AtomicValue::UntypedAtomic(s), other) if is_numeric(other) => (untyped_for_numeric_40(s, other)?, y.clone()),
                (other, AtomicValue::UntypedAtomic(s)) if is_numeric(other) => (x.clone(), untyped_for_numeric_40(s, other)?),
                _ => cast_pair(&x, &y, ns)?,
            };
            if compare_atomic_40_in(&p, &q, op, coll)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// An untypedAtomic S compared with the numeric OTHER under XPath 4.0
/// (spec:xpath-40#id-general-comparisons “General Comparisons”, the engine's UNTYPED-CAST-FOR-NUMERIC-PARTNER): `If
/// T is a numeric type or is derived from a numeric type, then V is cast
/// first to the primitive base type of T (one of xs:decimal, xs:double, or
/// xs:float); or if that fails, to xs:double' — and when that fails too,
/// FORG0001, as 3.1's cast to xs:double. The coupled half of the exact
/// comparison: `<a>1.1</a> = 1.1` compares two decimals, and is true.
fn untyped_for_numeric_40(s: &str, other: &AtomicValue) -> XdmResult<AtomicValue> {
    let cast = match other {
        AtomicValue::Integer(_) | AtomicValue::Decimal(_) => crate::value::Decimal::parse(s).map(AtomicValue::Decimal),
        AtomicValue::Float(_) => double_lexical(s).ok().map(|x| AtomicValue::Float(x as f32)),
        _ => None,
    };
    match cast {
        Some(v) => Ok(v),
        None => Ok(AtomicValue::Double(untyped_to_double(s)?)),
    }
}

/// General comparison under XPath 1.0 compatibility mode (XPath 3.1
/// §3.7.2's own rule list for that mode, in its order): a SINGLE boolean
/// operand turns the other into its effective boolean value; both are
/// atomized; `< <= > >=` put every item through `fn:number`; then a pair
/// with a numeric member compares as two doubles and any other pair as
/// strict general comparison does. The engine's answer since 2026-09-18,
/// and SaxonJ-HE 13.0's: `true() = 'abc'` is true, `true() < 2` false,
/// `false() = ()` true, `'abc' = 0` false.
pub fn general_compare_bc(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, ns: &StaticNs<'_>) -> XdmResult<bool> {
    general_compare_bc_in(a, b, op, ns, None)
}

/// [`general_compare_bc`] with two strings compared in the collation COLL
/// (cl plan-0666).
pub fn general_compare_bc_in(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, ns: &StaticNs<'_>, coll: Option<&crate::collation::Collation>) -> XdmResult<bool> {
    let single_boolean = |s: &[Item<'_>]| matches!(s, [Item::Atomic(AtomicValue::Boolean(_))]);
    let (a_bool, b_bool) = (single_boolean(a), single_boolean(b));
    // a single boolean against the other side's effective boolean value
    if a_bool != b_bool {
        let (x, y) = if a_bool { (a[0].atomize()?, AtomicValue::Boolean(ebv(b)?)) } else { (AtomicValue::Boolean(ebv(a)?), b[0].atomize()?) };
        return bc_pair(&x, &y, op, ns, coll);
    }
    // pair by pair, each atomized as it is met (cl plan-0666: the operands
    // were collected into vectors first, an allocation an item)
    for x in a {
        crate::metered::due_n(b.len().max(1), GENERAL_COMPARISON)?;
        let x = x.atomize()?;
        for y in b {
            if bc_pair(&x, &y.atomize()?, op, ns, coll)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// One pair of a general comparison in XPath 1.0 compatibility mode: `< <=
/// > >=' and a pair with a numeric member compare as two doubles
/// (fn:number), any other pair as strict general comparison does.
fn bc_pair(x: &AtomicValue, y: &AtomicValue, op: Cmp, ns: &StaticNs<'_>, coll: Option<&crate::collation::Collation>) -> XdmResult<bool> {
    if matches!(op, Cmp::Lt | Cmp::Le | Cmp::Gt | Cmp::Ge) || is_numeric(x) || is_numeric(y) {
        compare_atomic(&AtomicValue::Double(number(x)), &AtomicValue::Double(number(y)), op)
    } else {
        let (p, q) = cast_pair(x, y, ns)?;
        compare_atomic_in(&p, &q, op, coll)
    }
}

/// `V[1]`: XPath 1.0 compatibility mode's conversion of an argument whose
/// declared type is a single item (XPath 3.1 §3.1.5.2), and the first-item
/// rule of a 1.0 xsl:value-of or attribute value template.
pub fn first<'d>(seq: Seq<'d>) -> Seq<'d> {
    seq.into_iter().take(1).collect()
}

/// Value comparison (XPath 3.1 §3.7.1): `eq ne lt le gt ge`. Each operand
/// atomized; an empty operand makes the result the EMPTY SEQUENCE (not
/// false — `count($empty eq 1)` is 0, boolean-071); more than one item is
/// XPTY0004; an untypedAtomic is cast to xs:string (never to the other
/// operand's type, which is the general comparison's rule).
pub fn value_compare<'d>(a: &[Item<'_>], b: &[Item<'_>], op: Cmp) -> XdmResult<Seq<'d>> {
    value_compare_by(a, b, op, compare_atomic)
}

/// [`value_compare`] with two strings compared in the collation COLL (XPath
/// 3.1 §3.7.1; cl plan-0666), None the codepoint collation.
pub fn value_compare_in<'d>(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, coll: Option<&crate::collation::Collation>) -> XdmResult<Seq<'d>> {
    value_compare_by(a, b, op, |x, y, op| compare_atomic_in(x, y, op, coll))
}

/// [`value_compare`]'s operands, each pair decided by COMPARE.
fn value_compare_by<'d>(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, compare: impl Fn(&AtomicValue, &AtomicValue, Cmp) -> XdmResult<bool>) -> XdmResult<Seq<'d>> {
    let one = |s: &[Item<'_>]| -> XdmResult<Option<AtomicValue>> {
        match s {
            [] => Ok(None),
            [x] => Ok(Some(match x.atomize()? {
                AtomicValue::UntypedAtomic(u) => AtomicValue::String(u, StrType::Str),
                v => v,
            })),
            _ => Err(XdmError::new("XPTY0004", "a value comparison operand is a sequence of more than one item")),
        }
    };
    match (one(a)?, one(b)?) {
        (Some(x), Some(y)) => Ok(boolean(compare(&x, &y, op)?)),
        _ => Ok(Vec::new()),
    }
}

/// Value comparison under XPath 4.0 (spec:xpath-40#id-value-comparisons “Value Comparisons”; cl plan-0341):
/// [`value_compare`] with each pair compared as [`compare_atomic_40`] — an
/// untypedAtomic still cast to xs:string, which 4.0 did not change.
pub fn value_compare_40<'d>(a: &[Item<'_>], b: &[Item<'_>], op: Cmp) -> XdmResult<Seq<'d>> {
    value_compare_by(a, b, op, compare_atomic_40)
}

/// [`value_compare_40`] with two strings in the collation COLL (cl
/// plan-0666).
pub fn value_compare_40_in<'d>(a: &[Item<'_>], b: &[Item<'_>], op: Cmp, coll: Option<&crate::collation::Collation>) -> XdmResult<Seq<'d>> {
    value_compare_by(a, b, op, |x, y, op| compare_atomic_40_in(x, y, op, coll))
}

/// An untypedAtomic beside a number is CAST to xs:double (XPath 3.1 §3.7.2), and a
/// form that is not a double's is that cast failing: FORG0001, the engine's
/// answer and SaxonJ-HE 13.0's (math-0106: `$doc = 3` over empty elements).
/// Until 2026-09-19 it became NaN and the comparison answered false.
fn cast_pair(x: &AtomicValue, y: &AtomicValue, ns: &StaticNs<'_>) -> XdmResult<(AtomicValue, AtomicValue)> {
    use AtomicValue::*;
    // An untypedAtomic against a date, time or dateTime casts by that
    // type's lexical rules (FORG0001 when it does not fit) — SaxonJ-HE 13.0
    // on probe p43 d01–d06; the kernel refused the pair until step 41.
    let temporal = |s: &str, like: &AtomicValue| -> XdmResult<AtomicValue> {
        let (d, t) = match like {
            Date(_) => (true, false),
            Time(_) => (false, true),
            _ => (true, true),
        };
        let v = crate::value::parse_date_time(s, d, t)
            .ok_or_else(|| XdmError::new("FORG0001", format!("cannot cast \"{s}\" to {}", like.type_name())))?;
        Ok(match like {
            Date(_) => Date(v),
            Time(_) => Time(v),
            _ => DateTime(v),
        })
    };
    Ok(match (x, y) {
        // To xs:QName, in the expression's static context (XSLT30TS
        // choose-0106).
        (UntypedAtomic(s), QName(_)) => (QName(ns.cast_qname(s)?), y.clone()),
        (QName(_), UntypedAtomic(s)) => (x.clone(), QName(ns.cast_qname(s)?)),
        (UntypedAtomic(s), G(k, _)) => (G(*k, untyped_g(s, *k)?), y.clone()),
        (G(k, _), UntypedAtomic(s)) => (x.clone(), G(*k, untyped_g(s, *k)?)),
        (UntypedAtomic(s), Duration(d)) => (Duration(untyped_duration(s, d.kind)?), y.clone()),
        (Duration(d), UntypedAtomic(s)) => (x.clone(), Duration(untyped_duration(s, d.kind)?)),
        (UntypedAtomic(s), Date(_) | Time(_) | DateTime(_)) => (temporal(s, y)?, y.clone()),
        (Date(_) | Time(_) | DateTime(_), UntypedAtomic(s)) => (x.clone(), temporal(s, x)?),
        (UntypedAtomic(s), other) if is_numeric(other) => (Double(untyped_to_double(s)?), other.clone()),
        (other, UntypedAtomic(s)) if is_numeric(other) => (other.clone(), Double(untyped_to_double(s)?)),
        // To xs:boolean by ITS lexical rules, FORG0001 for anything else
        // (`'yes' = true()` — SaxonJ-HE 13.0, probe p43 g24–g26); the arm
        // read "anything but false or 0" as true until step 41.
        // to a binary type by its lexical rules (QT3 hexBinary-gt-24,
        // base64Binary-lt-24)
        (UntypedAtomic(s), HexBinary(_)) => (HexBinary(crate::value::hex_decode(s).ok_or_else(|| XdmError::new("FORG0001", format!("cannot cast \"{s}\" to xs:hexBinary")))?.into()), y.clone()),
        (HexBinary(_), UntypedAtomic(s)) => (x.clone(), HexBinary(crate::value::hex_decode(s).ok_or_else(|| XdmError::new("FORG0001", format!("cannot cast \"{s}\" to xs:hexBinary")))?.into())),
        (UntypedAtomic(s), Base64Binary(_)) => (Base64Binary(crate::value::base64_decode(s).ok_or_else(|| XdmError::new("FORG0001", format!("cannot cast \"{s}\" to xs:base64Binary")))?.into()), y.clone()),
        (Base64Binary(_), UntypedAtomic(s)) => (x.clone(), Base64Binary(crate::value::base64_decode(s).ok_or_else(|| XdmError::new("FORG0001", format!("cannot cast \"{s}\" to xs:base64Binary")))?.into())),
        (UntypedAtomic(s), Boolean(b)) => (Boolean(untyped_to_boolean(s)?), Boolean(*b)),
        (Boolean(b), UntypedAtomic(s)) => (Boolean(*b), Boolean(untyped_to_boolean(s)?)),
        (UntypedAtomic(s), String(t, _)) | (String(s, _), UntypedAtomic(t)) | (UntypedAtomic(s), UntypedAtomic(t)) => {
            (String(s.clone(), StrType::Str), String(t.clone(), StrType::Str))
        }
        _ => (x.clone(), y.clone()),
    })
}

/// An untypedAtomic cast to a Gregorian fragment, or FORG0001.
fn untyped_g(s: &str, kind: crate::gregorian::GKind) -> XdmResult<crate::value::DateTimeValue> {
    crate::gregorian::parse(s, kind).ok_or_else(|| XdmError::new("FORG0001", format!("cannot cast \"{s}\" to {}", kind.type_name())))
}

/// An untypedAtomic cast to a duration type, or FORG0001.
fn untyped_duration(s: &str, kind: crate::duration::DurKind) -> XdmResult<crate::duration::DurationValue> {
    crate::duration::DurationValue::parse(s, kind)
        .ok_or_else(|| XdmError::new("FORG0001", format!("cannot cast \"{s}\" to {}", kind.type_name())))?
        .checked()
}

// ---- fn: bodies --------------------------------------------------------

pub fn fn_count<'d>(seq: &[Item<'_>]) -> Seq<'d> {
    integer(seq.len() as i64)
}

pub fn fn_position<'d>(focus: &Focus<'_>) -> XdmResult<Seq<'d>> {
    focus.context_item()?;
    Ok(integer(focus.position as i64))
}

pub fn fn_last<'d>(focus: &Focus<'_>) -> XdmResult<Seq<'d>> {
    focus.context_item()?;
    Ok(integer(focus.size as i64))
}

pub fn fn_not<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    Ok(boolean(!ebv(seq)?))
}

/// `fn:string()` of the context item or of a ≤1-item argument.
pub fn fn_string<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:string#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_string_body(&seq)
}

/// [`fn_string`]'s body: its arguments converted — the compiled tier's by [`fn_string`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_string_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    match seq {
        [] => Ok(string("")),
        [one] => Ok(string(&one.string_value()?)),
        _ => Err(XdmError::new("XPTY0004", "fn:string of more than one item")),
    }
}

pub fn fn_name<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:name#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_name_body(&seq)
}

/// [`fn_name`]'s body: its arguments converted — the compiled tier's by [`fn_name`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_name_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    match seq {
        [] => Ok(string("")),
        [Item::Node(n)] => Ok(string(&n.name().map(|q| q.lexical()).unwrap_or_default())),
        [Item::Atomic(_)] => Err(XdmError::new("XPTY0004", "fn:name of an atomic value")),
        _ => Err(XdmError::new("XPTY0004", "fn:name of more than one item")),
    }
}

/// `fn:local-name`: a node's local name — a processing instruction's
/// target, "" for a node with no name — "" for the empty sequence,
/// XPTY0004 otherwise (the engine's answers and SaxonJ-HE 13.0's).
pub fn fn_local_name<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:local-name#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_local_name_body(&seq)
}

/// [`fn_local_name`]'s body: its arguments converted — the compiled tier's by [`fn_local_name`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_local_name_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    match seq {
        [] => Ok(string("")),
        [Item::Node(n)] => Ok(string(n.name().map(|q| q.local.as_ref()).unwrap_or(""))),
        [Item::Atomic(_)] => Err(XdmError::new("XPTY0004", "fn:local-name of an atomic value")),
        _ => Err(XdmError::new("XPTY0004", "fn:local-name of more than one item")),
    }
}

/// `fn:concat`: each argument ≤1 item, string values concatenated.
pub fn fn_concat<'d>(args: &[Seq<'_>]) -> XdmResult<Seq<'d>> {
    let param = &xdm_generated::function_table::VARIADIC_SIGNATURES[0].1.param;
    let args = args.iter().enumerate().map(|(i, a)| coerce::coerce_seq(a.clone(), param, i, false)).collect::<XdmResult<Vec<_>>>()?;
    fn_concat_body(&args)
}

/// [`fn_concat`]'s body: its arguments converted — the compiled tier's by [`fn_concat`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_concat_body<'d>(args: &[Seq<'_>]) -> XdmResult<Seq<'d>> {
    let mut out = String::new();
    for a in args {
        match a.as_slice() {
            [] => {}
            [one] => out.push_str(&one.string_value()?),
            _ => return Err(XdmError::new("XPTY0004", "fn:concat argument of more than one item")),
        }
    }
    Ok(string(&out))
}

/// An `xs:string?` argument by the function conversion rules (XPath 3.1
/// §3.1.5.2): atomized, empty as the zero-length string, more than one
/// item XPTY0004, a string or untypedAtomic as its string, anything else
/// XPTY0004. Under XPath 1.0 compatibility the FIRST item, through
/// fn:string — `contains(123, 2)` is true there (SaxonJ-HE 13.0).
pub fn string_arg(seq: &[Item<'_>], compat: bool, what: &str) -> XdmResult<Rc<str>> {
    if compat {
        return Ok(match seq.first() { Some(i) => Rc::from(i.string_value()?), None => Rc::from("") });
    }
    match seq {
        [] => Ok(Rc::from("")),
        // the argument's own characters, shared, not copied: a long
        // builtin's loop reads them in place, so no copy of its whole input
        // precedes its first read of the deadline (cl plan-0474, decision
        // 763: 1.3 to 3.3 ms for 64 MB, unread and unasked)
        [one] => match one.atomize()? {
            AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) => Ok(s),
            a => Err(XdmError::new("XPTY0004", format!("{what}: an {} is not an xs:string", a.type_name()))),
        },
        _ => Err(XdmError::new("XPTY0004", format!("{what}: a sequence of more than one item"))),
    }
}

/// fn:contains (F&O 3.1 §5.5.1) under the codepoint collation: a
/// zero-length second argument is contained in anything.
pub fn fn_contains<'d>(haystack: &[Item<'_>], needle: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:contains#2");
    let haystack = coerce::entry_arg(sig, 0, haystack, compat)?;
    let needle = coerce::entry_arg(sig, 1, needle, compat)?;
    fn_contains_body(&haystack, &needle, compat)
}

/// [`fn_contains`]'s body: its arguments converted — the compiled tier's by [`fn_contains`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_contains_body<'d>(haystack: &[Item<'_>], needle: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let h = string_arg(haystack, compat, "fn:contains argument 1")?;
    let n = string_arg(needle, compat, "fn:contains argument 2")?;
    Ok(boolean(h.contains(&*n)))
}

/// An `xs:string` argument — EXACTLY one, unlike [`string_arg`]'s
/// `xs:string?`: fn:translate's map and translation strings, fn:string-join's
/// separator. The empty sequence is XPTY0004 outside XPath 1.0
/// compatibility; inside it, V[1] of an empty V is empty and fn:string of
/// that is "" (XPath 3.1 §3.1.5.2) — so `translate('abc', (), 'b')` is "abc" there,
/// the spec's and the engine's answer (SaxonJ-HE 13.0 refuses it statically).
pub fn string_arg_one(seq: &[Item<'_>], compat: bool, what: &str) -> XdmResult<Rc<str>> {
    if !compat && seq.is_empty() {
        return Err(XdmError::new("XPTY0004", format!("{what}: an empty sequence where xs:string is required")));
    }
    string_arg(seq, compat, what)
}

/// An `xs:double` argument by the function conversion rules (XPath 3.1 §3.1.5.2):
/// atomized, exactly one item, a number promoted, an untypedAtomic CAST
/// (FORG0001 when it is not a double's form), anything else XPTY0004. Under
/// XPath 1.0 compatibility, fn:number of the first item — NaN for none, and
/// never an error.
pub fn double_arg(seq: &[Item<'_>], compat: bool, what: &str) -> XdmResult<f64> {
    if compat {
        return Ok(match seq.first() { Some(i) => number(&i.atomize()?), None => f64::NAN });
    }
    match seq {
        [one] => match one.atomize()? {
            // any number: 3.1's xs:double promotes each (a float and a
            // derived integer too), and 4.0's xs:numeric admits each as it is
            // — the declared row has converted it (plan-0134 S2: this check
            // refused an xs:float after 4.0's conversion had let it through)
            a @ (AtomicValue::Integer(_) | AtomicValue::DerivedInteger(..) | AtomicValue::Decimal(_) | AtomicValue::Float(_) | AtomicValue::Double(_)) => Ok(number(&a)),
            AtomicValue::UntypedAtomic(s) => untyped_to_double(&s),
            a => Err(XdmError::new("XPTY0004", format!("{what}: an {} is not an xs:double", a.type_name()))),
        },
        [] => Err(XdmError::new("XPTY0004", format!("{what}: an empty sequence where xs:double is required"))),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: a sequence of more than one item"))),
    }
}

/// fn:round of a double (F&O 3.1 §4.4.4): half toward POSITIVE infinity.
/// `x - floor(x)` is exact for every double, so the half is seen exactly —
/// `floor(x + 0.5)` is not, and rounds 0.49999999999999994 up to 1.
fn round_half_up(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// fn:substring (F&O 3.1 §5.4.3), read as the spec writes it: the
/// characters whose position p (from 1) satisfies
/// `round($start) <= p < round($start) + round($length)`, compared as
/// doubles, so NaN selects nothing and -INF + INF (NaN) nothing either.
/// A character is a CODE POINT — a surrogate pair counts once.
pub fn fn_substring<'d>(source: &[Item<'_>], start: &[Item<'_>], length: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:substring#3");
    let source = coerce::entry_arg(sig, 0, source, compat)?;
    let start = coerce::entry_arg(sig, 1, start, compat)?;
    let length = coerce::entry_opt(sig, 2, length, compat)?;
    fn_substring_body(&source, &start, length.as_deref(), compat)
}

/// [`fn_substring`]'s body: its arguments converted — the compiled tier's by [`fn_substring`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_substring_body<'d>(source: &[Item<'_>], start: &[Item<'_>], length: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let s = string_arg(source, compat, "fn:substring argument 1")?;
    let from = round_half_up(double_arg(start, compat, "fn:substring argument 2")?);
    let to = match length {
        Some(l) => from + round_half_up(double_arg(l, compat, "fn:substring argument 3")?),
        None => f64::INFINITY,
    };
    let out: String = s
        .chars()
        .enumerate()
        .filter(|(i, _)| {
            let p = (*i + 1) as f64;
            p >= from && p < to
        })
        .map(|(_, c)| c)
        .collect();
    Ok(string(&out))
}

/// fn:substring-before (F&O 3.1 §5.5.4) under the codepoint collation:
/// "" when either argument is empty or the second is not found.
pub fn fn_substring_before<'d>(a: &[Item<'_>], b: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:substring-before#2");
    let a = coerce::entry_arg(sig, 0, a, compat)?;
    let b = coerce::entry_arg(sig, 1, b, compat)?;
    fn_substring_before_body(&a, &b, compat)
}

/// [`fn_substring_before`]'s body: its arguments converted — the compiled tier's by [`fn_substring_before`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_substring_before_body<'d>(a: &[Item<'_>], b: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let h = string_arg(a, compat, "fn:substring-before argument 1")?;
    let n = string_arg(b, compat, "fn:substring-before argument 2")?;
    Ok(string(h.find(&*n).map(|i| &h[..i]).unwrap_or("")))
}

/// fn:substring-after (F&O 3.1 §5.5.5) under the codepoint collation: the
/// whole first argument when the second is "", "" when it is not found.
pub fn fn_substring_after<'d>(a: &[Item<'_>], b: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:substring-after#2");
    let a = coerce::entry_arg(sig, 0, a, compat)?;
    let b = coerce::entry_arg(sig, 1, b, compat)?;
    fn_substring_after_body(&a, &b, compat)
}

/// [`fn_substring_after`]'s body: its arguments converted — the compiled tier's by [`fn_substring_after`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_substring_after_body<'d>(a: &[Item<'_>], b: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let h = string_arg(a, compat, "fn:substring-after argument 1")?;
    let n = string_arg(b, compat, "fn:substring-after argument 2")?;
    Ok(string(h.find(&*n).map(|i| &h[i + n.len()..]).unwrap_or("")))
}

/// fn:starts-with (F&O 3.1 §5.5.2) under the codepoint collation.
pub fn fn_starts_with<'d>(a: &[Item<'_>], b: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:starts-with#2");
    let a = coerce::entry_arg(sig, 0, a, compat)?;
    let b = coerce::entry_arg(sig, 1, b, compat)?;
    fn_starts_with_body(&a, &b, compat)
}

/// [`fn_starts_with`]'s body: its arguments converted — the compiled tier's by [`fn_starts_with`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_starts_with_body<'d>(a: &[Item<'_>], b: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let h = string_arg(a, compat, "fn:starts-with argument 1")?;
    let n = string_arg(b, compat, "fn:starts-with argument 2")?;
    Ok(boolean(h.starts_with(&*n)))
}

/// fn:ends-with (F&O 3.1 §5.5.3) under the codepoint collation.
pub fn fn_ends_with<'d>(a: &[Item<'_>], b: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:ends-with#2");
    let a = coerce::entry_arg(sig, 0, a, compat)?;
    let b = coerce::entry_arg(sig, 1, b, compat)?;
    fn_ends_with_body(&a, &b, compat)
}

/// [`fn_ends_with`]'s body: its arguments converted — the compiled tier's by [`fn_ends_with`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_ends_with_body<'d>(a: &[Item<'_>], b: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let h = string_arg(a, compat, "fn:ends-with argument 1")?;
    let n = string_arg(b, compat, "fn:ends-with argument 2")?;
    Ok(boolean(h.ends_with(&*n)))
}

/// fn:translate (F&O 3.1 §5.4.9): each character's FIRST position in the
/// map string decides it — replaced by the translation string's character
/// at that position, or dropped when the translation string is shorter.
pub fn fn_translate<'d>(arg: &[Item<'_>], map: &[Item<'_>], trans: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:translate#3");
    let arg = coerce::entry_arg(sig, 0, arg, compat)?;
    let map = coerce::entry_arg(sig, 1, map, compat)?;
    let trans = coerce::entry_arg(sig, 2, trans, compat)?;
    fn_translate_body(&arg, &map, &trans, compat)
}

/// [`fn_translate`]'s body: its arguments converted — the compiled tier's by [`fn_translate`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_translate_body<'d>(arg: &[Item<'_>], map: &[Item<'_>], trans: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let s = string_arg(arg, compat, "fn:translate argument 1")?;
    let map: Vec<char> = string_arg_one(map, compat, "fn:translate argument 2")?.chars().collect();
    let trans: Vec<char> = string_arg_one(trans, compat, "fn:translate argument 3")?.chars().collect();
    // the deadline read every STRIDE characters (cl plan-0469, decision 752)
    let mut out = String::with_capacity(s.len());
    for (k, c) in s.chars().enumerate() {
        if k % crate::metered::STRIDE == 0 {
            crate::metered::due_running(crate::metered::STRIDE, "fn:translate")?;
        }
        match map.iter().position(|m| *m == c) {
            None => out.push(c),
            Some(i) => out.extend(trans.get(i).copied()),
        }
    }
    Ok(string(&out))
}

/// fn:normalize-space (F&O 3.1 §5.4.5): XML's S — space, tab, CR, LF, and
/// nothing else (a no-break space stays) — stripped at both ends and
/// collapsed to one space inside.
pub fn fn_normalize_space<'d>(arg: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:normalize-space#1");
    let arg = coerce::entry_arg(sig, 0, arg, compat)?;
    fn_normalize_space_body(&arg, compat)
}

/// [`fn_normalize_space`]'s body: its arguments converted — the compiled tier's by [`fn_normalize_space`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_normalize_space_body<'d>(arg: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let s = string_arg(arg, compat, "fn:normalize-space")?;
    let words: Vec<&str> = s.split([' ', '\t', '\n', '\r']).filter(|w| !w.is_empty()).collect();
    Ok(string(&words.join(" ")))
}

/// fn:upper-case (F&O 3.1 §5.4.7): Unicode's default FULL case mapping,
/// which may change the length — ß is SS — over the engine's own tables
/// ([`crate::unicode::upper_case`]).
pub fn fn_upper_case<'d>(arg: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:upper-case#1");
    let arg = coerce::entry_arg(sig, 0, arg, compat)?;
    fn_upper_case_body(&arg, compat)
}

/// [`fn_upper_case`]'s body: its arguments converted — the compiled tier's by [`fn_upper_case`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_upper_case_body<'d>(arg: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    Ok(string(&crate::unicode::upper_case_metered(&string_arg(arg, compat, "fn:upper-case")?)?))
}

/// fn:lower-case (F&O 3.1 §5.4.8): Unicode's default full case mapping,
/// including its one context — a capital sigma at the end of a word is
/// ς (Final_Sigma). The engine's answer; SaxonJ-HE 13.0 maps every Σ to
/// σ, which the default mapping does not.
pub fn fn_lower_case<'d>(arg: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:lower-case#1");
    let arg = coerce::entry_arg(sig, 0, arg, compat)?;
    fn_lower_case_body(&arg, compat)
}

/// [`fn_lower_case`]'s body: its arguments converted — the compiled tier's by [`fn_lower_case`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_lower_case_body<'d>(arg: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    Ok(string(&crate::unicode::lower_case_metered(&string_arg(arg, compat, "fn:lower-case")?)?))
}

/// fn:string-join (F&O 3.1 §5.4.2): `$arg1 as xs:anyAtomicType*` — every
/// item atomized and cast to a string, a SEQUENCE parameter, so XPath 1.0
/// compatibility does not take its first item — joined by `$arg2 as
/// xs:string`, "" when absent.
pub fn fn_string_join<'d>(items: &[Item<'_>], sep: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:string-join#2");
    let items = coerce::entry_arg(sig, 0, items, compat)?;
    let sep = coerce::entry_opt(sig, 1, sep, compat)?;
    fn_string_join_body(&items, sep.as_deref(), compat)
}

/// [`fn_string_join`]'s body: its arguments converted — the compiled tier's by [`fn_string_join`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_string_join_body<'d>(items: &[Item<'_>], sep: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let sep = match sep {
        Some(s) => string_arg_one(s, compat, "fn:string-join argument 2")?,
        None => Rc::from(""),
    };
    let parts: Vec<String> = items.iter().map(|i| i.atomize().map(|a| a.string_value())).collect::<XdmResult<_>>()?;
    Ok(string(&parts.join(&sep)))
}

/// `E1 ! E2`, the simple map operator (XPath 3.1 §3.15): E2 once per item
/// of E1, that item the context item, its position and E1's length the
/// context position and size; the results CONCATENATED in E1's order —
/// items of any kind, and no document-order sorting, which is what
/// distinguishes it from a path step.
pub fn simple_map<'d, F>(input: Seq<'d>, map: F) -> XdmResult<Seq<'d>>
where
    F: Fn(&Focus<'d>) -> XdmResult<Seq<'d>>,
{
    let size = input.len();
    let mut out = Vec::new();
    for (i, item) in input.into_iter().enumerate() {
        let focus = Focus { item: Some(item), position: i + 1, size };
        out.extend(map(&focus)?);
    }
    Ok(out)
}

/// fn:data (F&O 3.1 §2.4): every item atomized — a node to its typed value,
/// which with no schema is its string value as xs:untypedAtomic; an atomic
/// value to itself. `item()*` in and out, so XPath 1.0 compatibility does
/// not touch it.
pub fn fn_data<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    seq.iter().map(|i| i.atomize().map(Item::Atomic)).collect()
}

/// fn:number (F&O 3.1 §4.5.1): `$arg as xs:anyAtomicType?` atomized and
/// cast to xs:double, and where the cast would fail — a string that is not a
/// double's lexical form, a date — NaN, never an error; the empty sequence
/// is NaN too. More than one item is XPTY0004, except under XPath 1.0
/// compatibility, where it is the first item's (XPath 3.1 §3.1.5.2's V[1]).
pub fn fn_number<'d>(seq: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:number#1");
    let seq = coerce::entry_arg(sig, 0, seq, compat)?;
    fn_number_body(&seq, compat)
}

/// [`fn_number`]'s body: its arguments converted — the compiled tier's by [`fn_number`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_number_body<'d>(seq: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let one = match seq {
        [] => return Ok(double(f64::NAN)),
        [one] => one,
        [first, ..] if compat => first,
        _ => return Err(XdmError::new("XPTY0004", "fn:number of a sequence of more than one item")),
    };
    Ok(double(number_of(&one.atomize()?)))
}

/// An atomic value cast to xs:double, NaN where the cast fails — fn:number's
/// rule. A string or untypedAtomic by the xs:double lexical rules — `INF`,
/// `+INF`, `-INF`, `NaN`, not the Java `Infinity`; `-0` keeps its sign.
/// true is 1 and false 0.
fn number_of(a: &AtomicValue) -> f64 {
    match a {
        AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) => double_lexical(s).unwrap_or(f64::NAN),
        AtomicValue::Integer(_) | AtomicValue::DerivedInteger(..) | AtomicValue::Decimal(_) | AtomicValue::Double(_) | AtomicValue::Float(_) | AtomicValue::Boolean(_) => number(a),
        AtomicValue::Date(_) | AtomicValue::Time(_) | AtomicValue::DateTime(_) | AtomicValue::QName(_) | AtomicValue::Duration(_)
        | AtomicValue::AnyUri(_) | AtomicValue::HexBinary(_) | AtomicValue::Base64Binary(_) | AtomicValue::G(..) => f64::NAN,
    }
}

/// The tunnel parameters a call passes on (XSLT 3.0 §10.1.3): the
/// instruction's own `<xsl:with-param tunnel="yes">` OVERLAID on the base
/// set — "the tunnel parameters that were passed to that template", or
/// empty where there is no enclosing template (a global, an attribute set,
/// a stylesheet function).
pub fn overlay_params<'d>(base: &Params<'d>, new: &Params<'d>) -> Vec<(&'static str, Seq<'d>)> {
    let mut out: Vec<(&'static str, Seq<'d>)> = new.to_vec();
    for (n, v) in base {
        if !out.iter().any(|(m, _)| m == n) {
            out.push((n, v.clone()));
        }
    }
    out
}

/// A generated comment's text, XSLT 3.0 §11.5: "the processor must insert
/// a space after any occurrence of x2D (hyphen) that is followed by another
/// occurrence of x2D (hyphen) or that ends the comment". Read against the
/// ORIGINAL string — `a---b` is `a- - -b` — and it is the NODE that carries
/// the spacing, not only its serialized form (engine = SaxonJ-HE 13.0,
/// 2026-09-22).
pub fn comment_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, c) in chars.iter().enumerate() {
        out.push(*c);
        if *c == '-' && (i + 1 == chars.len() || chars[i + 1] == '-') {
            out.push(' ');
        }
    }
    out
}

/// A dynamic error as an expression's value — for the printer, where a
/// condition it resolved at print time (an unknown decimal-format name)
/// must still be raised when, and only if, the expression is evaluated.
pub fn dynamic_error<'d>(code: &str, message: &str) -> XdmResult<Seq<'d>> {
    Err(XdmError::new(code, message.to_string()))
}

/// fn:base-uri (F&O 3.1 §2.5; XDM 3.1 §5.2): empty for an empty argument;
/// otherwise the node's document's base URI with every ancestor-or-self
/// `xml:base` applied outermost first — an absolute one replacing it, a
/// relative one resolved against it (RFC 3986 §5.2), a zero-length one
/// ignored — as the engine's %EFFECTIVE-BASE-URI folds them. Empty when no
/// base URI results. An item that is not a node is XPTY0004. The value is
/// an xs:string here: the kernel has no xs:anyURI.
pub fn fn_base_uri<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:base-uri#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_base_uri_body(&seq)
}

/// [`fn_base_uri`]'s body: its arguments converted — the compiled tier's by [`fn_base_uri`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_base_uri_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    const XML: &str = "http://www.w3.org/XML/1998/namespace";
    let node = match seq {
        [] => return Ok(Vec::new()),
        [Item::Node(n)] => *n,
        [_] => return Err(XdmError::new("XPTY0004", "fn:base-uri: the argument is not a node")),
        _ => return Err(XdmError::new("XPTY0004", "fn:base-uri: a sequence of more than one item")),
    };
    if node.kind() == NodeKind::Namespace {
        crate::notice::met(crate::notice::BASE_OF_NAMESPACE);
    }
    let mut chain = vec![node];
    while let Some(p) = chain.last().and_then(|n| n.parent()) {
        chain.push(p);
    }
    let mut base: Option<String> = node.document().base_uri.clone();
    for n in chain.iter().rev() {
        // A node an external entity began takes the entity's URI, as
        // though it carried an absolute xml:base; its own xml:base then
        // resolves against that (XSLT30TS base-uri-051, resolve-uri-021).
        if let Some(e) = n.entity_base() {
            base = Some(e.to_string());
        }
        let Some(v) = n.attributes().find(|a| {
            a.name().map(|q| q.namespace.as_deref() == Some(XML) && &*q.local == "base").unwrap_or(false)
        }) else {
            continue;
        };
        let v = v.value().unwrap_or("").to_string();
        base = match base {
            _ if v.is_empty() => base,
            None => Some(v),
            Some(b) => Some(resolve_reference(&v, &b)),
        };
    }
    Ok(base.filter(|b| !b.is_empty()).map(|b| string(&b)).unwrap_or_default())
}

/// REFERENCE resolved against BASE by RFC 3986 §5.2.2, dot segments
/// removed (§5.2.4): what the engine's PURI:MERGE-URIS answers for an
/// xml:base, including a BASE that is a bare path (the engine records a
/// parsed file's base URI as its path).
pub fn resolve_reference(reference: &str, base: &str) -> String {
    fn scheme_end(s: &str) -> Option<usize> {
        let i = s.find(':')?;
        let scheme = &s[..i];
        let mut cs = scheme.chars();
        (cs.next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
            && cs.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
        .then_some(i)
    }
    // (scheme, authority, path, query) of a URI reference; the fragment dropped
    fn split(s: &str) -> (Option<&str>, Option<&str>, &str, Option<&str>) {
        let s = s.split('#').next().unwrap_or("");
        let (scheme, rest) = match scheme_end(s) {
            Some(i) => (Some(&s[..i]), &s[i + 1..]),
            None => (None, s),
        };
        let (authority, rest) = match rest.strip_prefix("//") {
            Some(r) => {
                let end = r.find(['/', '?']).unwrap_or(r.len());
                (Some(&r[..end]), &r[end..])
            }
            None => (None, rest),
        };
        let (path, query) = match rest.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (rest, None),
        };
        (scheme, authority, path, query)
    }
    fn remove_dots(path: &str) -> String {
        let mut out: Vec<&str> = Vec::new();
        let segments: Vec<&str> = path.split('/').collect();
        for (i, seg) in segments.iter().enumerate() {
            let last = i + 1 == segments.len();
            match *seg {
                "." => {
                    if last {
                        out.push("");
                    }
                }
                ".." => {
                    if out.len() > 1 || (out.len() == 1 && !out[0].is_empty()) {
                        out.pop();
                    }
                    if last {
                        out.push("");
                    }
                }
                s => out.push(s),
            }
        }
        out.join("/")
    }
    let (rs, ra, rp, rq) = split(reference);
    if rs.is_some() {
        return reference.to_string();
    }
    let (bs, ba, bp, bq) = split(base);
    let (authority, path, query) = if ra.is_some() {
        (ra, remove_dots(rp), rq)
    } else if rp.is_empty() {
        (ba, bp.to_string(), rq.or(bq))
    } else if rp.starts_with('/') {
        (ba, remove_dots(rp), rq)
    } else {
        let merged = if ba.is_some() && bp.is_empty() {
            format!("/{rp}")
        } else {
            match bp.rfind('/') {
                Some(i) => format!("{}{rp}", &bp[..=i]),
                None => rp.to_string(),
            }
        };
        (ba, remove_dots(&merged), rq)
    };
    let mut out = String::new();
    if let Some(s) = bs {
        out.push_str(s);
        out.push(':');
    }
    if let Some(a) = authority {
        out.push_str("//");
        out.push_str(a);
    }
    out.push_str(&path);
    if let Some(q) = query {
        out.push('?');
        out.push_str(q);
    }
    out
}

/// An NCName (Namespaces in XML 1.0 §3, over XML 1.0 Fifth Edition's
/// NameStartChar / NameChar). Until step 47 this approximated both with
/// Unicode's alphabetic/alphanumeric classes; the exact productions live
/// with the xs:string family in value.rs, and there is one definition.
pub fn is_ncname(s: &str) -> bool {
    crate::value::is_xml_ncname(s)
}

/// xsl:processing-instruction (XSLT 3.0 §11.6): TARGET must be an NCName
/// and a PITarget — not `xml` in any mix of case — or XTDE0890. DATA is the
/// instruction's simple content with its leading white space removed
/// (§5.7.2, the one extra rule for this instruction) and every `?>` split
/// by a space, as the engine's %ADJUST-PI-DATA does to the NODE, not only
/// its serialization (XSLT30TS node-1906).
pub fn xsl_processing_instruction(out: &mut Builder, target: &str, data: &str) -> XdmResult<()> {
    if !is_ncname(target) || target.eq_ignore_ascii_case("xml") {
        return Err(XdmError::new(
            "XTDE0890",
            format!("xsl:processing-instruction: `{target}` is not an NCName and a PITarget"),
        ));
    }
    let data = data.trim_start_matches([' ', '\t', '\r', '\n']).replace("?>", "? >");
    out.processing_instruction(target, &data);
    Ok(())
}

/// xsl:namespace (XSLT 3.0 §11.7): a namespace node PREFIX → URI on the
/// element being built, with the engine's checks in the engine's order —
/// XTDE0920 (a prefix that is neither empty nor an NCName, or is `xmlns`),
/// XTDE0930 (a zero-length URI), XTDE0925 (`xml` and the XML namespace
/// bound only to each other), XTDE0905 (the xmlns namespace), XTDE0440 (a
/// default namespace on an element in no namespace), XTDE0430 (a prefix
/// a namespace node already on the element binds otherwise, §5.7.1: "two
/// or more namespace nodes having the same name but different string
/// values"). A prefix only the element's OWN NAME carries is no namespace
/// node: §5.7.3's fixup renames the element (Builder::namespace; until
/// plan-0055 that was XTDE0430 here, namespace-2614/2615,
/// namespace-alias-1903). At a document's or a sequence's top level there
/// is no element: XTDE0420.
pub fn xsl_namespace(out: &mut Builder, prefix: &str, uri: &str) -> XdmResult<()> {
    const XML: &str = "http://www.w3.org/XML/1998/namespace";
    if !prefix.is_empty() && (prefix == "xmlns" || !is_ncname(prefix)) {
        return Err(XdmError::new("XTDE0920", format!("xsl:namespace: `{prefix}` is not an NCName (or is xmlns)")));
    }
    if uri.is_empty() {
        return Err(XdmError::new("XTDE0930", "xsl:namespace: the URI is a zero-length string"));
    }
    if (prefix == "xml") != (uri == XML) {
        return Err(XdmError::new(
            "XTDE0925",
            format!("xsl:namespace: the xml prefix and the XML namespace are bound only to each other, not `{prefix}` to `{uri}`"),
        ));
    }
    if uri == "http://www.w3.org/2000/xmlns/" {
        return Err(XdmError::new("XTDE0905", "xsl:namespace: the xmlns namespace cannot be bound"));
    }
    let Some((name, declared)) = out.open_element() else {
        return Err(XdmError::new("XTDE0420", "xsl:namespace: a namespace node where there is no element to receive it"));
    };
    let element_uri = name.namespace.as_deref().unwrap_or("");
    if prefix.is_empty() && element_uri.is_empty() {
        return Err(XdmError::new(
            "XTDE0440",
            format!("xsl:namespace: a default namespace node ({uri}) on an element in no namespace"),
        ));
    }
    if declared.iter().any(|(p, u)| &**p == prefix && &**u != uri) {
        return Err(XdmError::new(
            "XTDE0430",
            format!("xsl:namespace: `{prefix}` is already bound to another URI on this element"),
        ));
    }
    out.namespace(prefix, uri);
    Ok(())
}

/// The root of the tree containing the context item, for a leading `/`
/// (XPath 3.1 §3.3.1): "and if the root is not a document node, a dynamic
/// error is raised [err:XPDY0050]". A parentless element — one bound by
/// `as="element()"` — is such a tree (XSLT30TS sequence-0135); taking the
/// owning arena document instead answered the element.
pub fn root_node<'d>(focus: &Focus<'d>) -> XdmResult<Seq<'d>> {
    let mut r = focus.node()?;
    while let Some(p) = r.parent() {
        r = p;
    }
    if r.kind() != NodeKind::Document {
        return Err(XdmError::new(
            "XPDY0050",
            "the root of the tree containing the context item is not a document node",
        ));
    }
    Ok(vec![Item::Node(r)])
}

/// An argument under XPath 1.0 compatibility where a number is wanted:
/// fn:number of the FIRST item, NaN for none — `format-number('12', '0')`
/// is 12 and `format-number(true(), '0')` 1 in a version="1.0"
/// stylesheet (engine = SaxonJ-HE 13.0, 2026-09-20).
pub fn compat_number<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    Ok(double(match seq.first() { Some(i) => number(&i.atomize()?), None => f64::NAN }))
}

/// A decimal format's properties fn:format-number reads at run time (F&O
/// 3.1 §4.7.1). The picture's own characters — digit, separators, percent
/// — were read at compile time, when the printer parsed the picture.
pub struct DecimalFormat {
    pub decimal_separator: char,
    pub grouping_separator: char,
    pub minus_sign: char,
    pub nan: &'static str,
    pub infinity: &'static str,
}

impl DecimalFormat {
    /// The default decimal format (XPath 3.1 §2.1.1).
    pub const DEFAULT: DecimalFormat = DecimalFormat {
        decimal_separator: '.',
        grouping_separator: ',',
        minus_sign: '-',
        nan: "NaN",
        infinity: "Infinity",
    };
}

/// One sub-picture as the engine's %PARSE-SUB-PICTURE analysed it (F&O 3.1
/// §4.7.3/§4.7.4): printed as a literal, since a picture is a literal in
/// almost every stylesheet and a compiled tier parses it once, at compile
/// time. `regular` is the repeating grouping interval, 0 for none.
pub struct SubPicture {
    pub prefix: &'static str,
    pub suffix: &'static str,
    pub min_int: usize,
    pub min_frac: usize,
    pub max_frac: usize,
    pub int_groups: &'static [usize],
    pub regular: usize,
    pub multiplier: u32,
    pub exp_char: Option<char>,
    pub min_exp: usize,
    pub zero_digit: char,
}

/// A sub-picture, or the FODF1310 its analysis raised — raised when THIS
/// sub-picture is the one the value's sign selects, which is when the
/// engine analyses it.
pub enum Picture {
    Valid(SubPicture),
    Invalid(&'static str),
}

/// fn:format-number (F&O 3.1 §4.7.5) with the picture analysed at compile
/// time: NEG is the negative sub-picture when the picture has one. Empty
/// or NaN is the format's NaN; infinity its infinity string between the
/// sub-picture's prefix and suffix; a negative value with no negative
/// sub-picture gets the minus sign in front. For xs:double, negative zero
/// is negative (`-0').
pub fn format_number<'d>(value: &[Item<'_>], pos: &Picture, neg: Option<&Picture>, df: &DecimalFormat) -> XdmResult<Seq<'d>> {
    let v = match value {
        [] => None,
        [one] => Some(match one.atomize()? {
            AtomicValue::UntypedAtomic(s) => AtomicValue::Double(untyped_to_double(&s)?),
            a if is_numeric(&a) => a,
            a => return Err(XdmError::new("XPTY0004", format!("fn:format-number: an {} is not numeric", a.type_name()))),
        }),
        _ => return Err(XdmError::new("XPTY0004", "fn:format-number: more than one item")),
    };
    let negative = match &v {
        Some(AtomicValue::Integer(i)) => i.is_negative(),
        Some(AtomicValue::Decimal(d)) => d.is_negative(),
        Some(AtomicValue::Double(d)) => *d < 0.0 || (*d == 0.0 && d.is_sign_negative()),
        _ => false,
    };
    let chosen = match (negative, neg) {
        (true, Some(n)) => n,
        _ => pos,
    };
    let sp = match chosen {
        Picture::Valid(sp) => sp,
        Picture::Invalid(msg) => return Err(XdmError::new("FODF1310", *msg)),
    };
    let implicit_sign = negative && neg.is_none();
    let sign = if implicit_sign { df.minus_sign.to_string() } else { String::new() };
    let (digits, exp10) = match &v {
        None => return Ok(string(df.nan)),
        Some(AtomicValue::Double(d)) if d.is_nan() => return Ok(string(df.nan)),
        Some(AtomicValue::Double(d)) if d.is_infinite() => {
            return Ok(string(&format!("{sign}{}{}{}", sp.prefix, df.infinity, sp.suffix)));
        }
        Some(AtomicValue::Double(d)) => double_digits(d.abs()),
        Some(AtomicValue::Integer(i)) => (i.abs().to_string(), 0),
        Some(AtomicValue::Decimal(d)) => (d.unscaled.abs().to_string(), -(d.scale as i64)),
        Some(_) => unreachable!("only numerics reach here"),
    };
    Ok(string(&format!("{sign}{}", format_positive(&digits, exp10, sp, df))))
}

/// A finite non-negative double as DIGITS × 10^EXP from its SHORTEST
/// round-trip rendering, as the engine's %EXACT-RATIONAL reads it: 1e25
/// formats as 1 and 25 zeros, not the binary value's 10000000000000000905969664.
fn double_digits(d: f64) -> (String, i64) {
    let sci = format!("{d:e}");
    let (mant, e) = sci.split_once('e').expect("{:e} has an exponent");
    let e: i64 = e.parse().expect("an integer exponent");
    let frac_len = mant.split_once('.').map(|(_, f)| f.len() as i64).unwrap_or(0);
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_start_matches('0');
    (if digits.is_empty() { "0".to_string() } else { digits.to_string() }, e - frac_len)
}

/// DIGITS × 10^EXP rounded half-to-even to an integer, as a digit string.
fn round_half_even(digits: &str, exp: i64) -> String {
    if exp >= 0 {
        return format!("{digits}{}", "0".repeat(exp as usize));
    }
    let cut = (-exp) as usize;
    let padded = format!("{}{digits}", "0".repeat((cut + 1).saturating_sub(digits.len())));
    let (kept, dropped) = padded.split_at(padded.len() - cut);
    let first = dropped.as_bytes()[0];
    let rest_nonzero = dropped.bytes().skip(1).any(|b| b != b'0');
    let last_odd = (kept.as_bytes()[kept.len() - 1] - b'0') % 2 == 1;
    let up = first > b'5' || (first == b'5' && (rest_nonzero || last_odd));
    if !up {
        return kept.to_string();
    }
    let mut out: Vec<u8> = kept.bytes().collect();
    let mut i = out.len();
    loop {
        if i == 0 {
            out.insert(0, b'1');
            break;
        }
        i -= 1;
        if out[i] == b'9' {
            out[i] = b'0';
        } else {
            out[i] += 1;
            break;
        }
    }
    String::from_utf8(out).expect("ASCII digits")
}

/// ASCII DIGITS rendered in ZERO's digit family.
fn in_family(digits: &str, zero: char) -> String {
    digits.chars().map(|c| char::from_u32(zero as u32 + (c as u32 - '0' as u32)).unwrap_or(c)).collect()
}

/// The engine's %APPLY-GROUPING: literal positions from the right, or a
/// repeating interval when the picture's positions were regular.
fn apply_grouping(int_digits: &str, sp: &SubPicture, sep: char) -> String {
    if sp.regular == 0 && sp.int_groups.is_empty() {
        return int_digits.to_string();
    }
    let chars: Vec<char> = int_digits.chars().collect();
    let mut out: Vec<char> = Vec::new();
    for (slot, c) in chars.iter().rev().enumerate() {
        let group = if sp.regular > 0 { slot % sp.regular == 0 } else { sp.int_groups.contains(&slot) };
        if slot > 0 && group {
            out.push(sep);
        }
        out.push(*c);
    }
    out.iter().rev().collect()
}

/// The engine's FORMAT-POSITIVE-WITH-SUB-PICTURE over DIGITS × 10^EXP.
fn format_positive(digits: &str, exp: i64, sp: &SubPicture, df: &DecimalFormat) -> String {
    let mut exp = exp + match sp.multiplier {
        100 => 2,
        1000 => 3,
        _ => 0,
    };
    let zero_value = digits.bytes().all(|b| b == b'0');
    let mut exp_out: i64 = 0;
    if sp.exp_char.is_some() && !zero_value {
        let want = sp.min_int.max(1) as i64;
        exp_out = digits.len() as i64 + exp - want;
        exp -= exp_out;
    }
    let scale = sp.max_frac;
    let scaled = round_half_even(digits, exp + scale as i64);
    let scaled = format!("{}{scaled}", "0".repeat((scale + 1).saturating_sub(scaled.len())));
    let (int_part, frac_part) = scaled.split_at(scaled.len() - scale);
    let int_part = int_part.trim_start_matches('0');
    let int_digits = if int_part.is_empty() && sp.min_int == 0 {
        String::new()
    } else {
        let int_part = if int_part.is_empty() { "0" } else { int_part };
        format!("{}{int_part}", "0".repeat(sp.min_int.saturating_sub(int_part.len())))
    };
    let mut frac = frac_part.to_string();
    while frac.len() > sp.min_frac && frac.ends_with('0') {
        frac.pop();
    }
    let mut out = String::from(sp.prefix);
    out.push_str(&apply_grouping(&in_family(&int_digits, sp.zero_digit), sp, df.grouping_separator));
    if !frac.is_empty() {
        out.push(df.decimal_separator);
        out.push_str(&in_family(&frac, sp.zero_digit));
    }
    if let Some(e) = sp.exp_char {
        out.push(e);
        if exp_out < 0 {
            out.push(df.minus_sign);
        }
        let es = exp_out.unsigned_abs().to_string();
        let es = format!("{}{es}", "0".repeat(sp.min_exp.saturating_sub(es.len())));
        out.push_str(&in_family(&es, sp.zero_digit));
    }
    out.push_str(sp.suffix);
    out
}

/// fn:round (F&O 3.1 §4.4.4): the value rounded to PRECISION decimal places
/// (a negative precision rounds to a power of ten), an exact half towards
/// POSITIVE infinity, the type kept — integer, decimal, double. Empty is
/// empty; an untypedAtomic is cast to xs:double; any other type, or more
/// than one item, is XPTY0004. PRECISION, when given, is one xs:integer.
///
/// A double is rounded at its EXACT value, as the section's own note says
/// (`round(35.425e0, 2)` is 35.42, since the double is 35.42499999…): the
/// engine scaled in floating point, where 2.675e0 × 100 is exactly 267.5,
/// until the Rust tier's step 37 found it (SaxonJ-HE 13.0 = the note).
pub fn fn_round<'d>(arg: &[Item<'_>], precision: Option<&[Item<'_>]>) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:round#2");
    let arg = coerce::entry_arg(sig, 0, arg, false)?;
    let precision = coerce::entry_opt(sig, 1, precision, false)?;
    fn_round_body(&arg, precision.as_deref())
}

/// [`fn_round`]'s body: its arguments converted — the compiled tier's by [`fn_round`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_round_body<'d>(arg: &[Item<'_>], precision: Option<&[Item<'_>]>) -> XdmResult<Seq<'d>> {
    let p: i64 = match precision {
        None => 0,
        Some([one]) => match one.atomize()? {
            // a precision past i64 rounds as the extreme of i64 would
            AtomicValue::Integer(i) => i.to_i64().unwrap_or(if i.is_negative() { i64::MIN } else { i64::MAX }),
            AtomicValue::UntypedAtomic(s) => s
                .trim()
                .parse::<i64>()
                .map_err(|_| XdmError::new("FORG0001", format!("fn:round: `{s}` is not an xs:integer precision")))?,
            a => return Err(XdmError::new("XPTY0004", format!("fn:round: an {} precision is not an xs:integer", a.type_name()))),
        },
        Some(_) => return Err(XdmError::new("XPTY0004", "fn:round: the precision must be exactly one xs:integer")),
    };
    let v = match arg {
        [] => return Ok(Vec::new()),
        [one] => one.atomize()?,
        _ => return Err(XdmError::new("XPTY0004", "fn:round: a sequence of more than one item")),
    };
    match v {
        AtomicValue::Integer(i) => {
            if p >= 0 {
                return Ok(big_integer(i));
            }
            // a multiple of 10^-p, an exact half towards positive infinity:
            // floor((i + m/2) / m) * m
            let digits = i.abs().to_string().len() as i64;
            if -p > digits + 1 {
                return Ok(integer(0));
            }
            let m = Int::pow10((-p) as u32);
            let half = m.div_rem(&Int::from(2)).expect("2 > 0").0;
            let n = i.add(&half);
            let (q, r) = n.div_rem(&m).expect("m > 0");
            let q = if r.is_negative() { q.sub(&Int::from(1)) } else { q };
            Ok(big_integer(q.mul(&m)))
        }
        AtomicValue::Decimal(d) => Ok(decimal_of(round_decimal(&d, p, false))),
        AtomicValue::Double(x) => Ok(double(round_double_at(x, p))),
        AtomicValue::Float(x) => Ok(vec![Item::Atomic(AtomicValue::Float(round_double_at(x as f64, p) as f32))]),
        AtomicValue::UntypedAtomic(s) => Ok(double(round_double_at(untyped_to_double(&s)?, p))),
        a => Err(XdmError::new("XPTY0004", format!("fn:round: an {} is not numeric", a.type_name()))),
    }
}

/// X rounded at its exact value to a multiple of 10^−P, an exact half
/// towards positive infinity. A finite double's decimal expansion ends
/// within 1074 fractional digits, so `{:.1100}` prints it EXACTLY; the
/// digits are rounded as text and read back, the one rounding the result
/// takes. NaN, the infinities and the zeros are their own answer, and a
/// negative value that rounds to zero is −0.
fn round_double_at(x: f64, p: i64) -> f64 {
    round_double_exact(x, p, false)
}

/// [`round_double_at`] with the HALF rule chosen: towards positive infinity
/// (fn:round), or to the EVEN neighbour (fn:round-half-to-even, EVEN).
fn round_double_exact(x: f64, p: i64, even: bool) -> f64 {
    const PLACES: i64 = 1100;
    if !x.is_finite() || x == 0.0 || p >= PLACES {
        return x;
    }
    let negative = x < 0.0;
    if p < -400 {
        // every finite double is below 10^309: nothing is left
        return if negative { -0.0 } else { 0.0 };
    }
    let exact = format!("{:.1100}", x.abs());
    let digits: String = exact.chars().filter(|c| *c != '.').collect();
    let cut = (PLACES - p) as usize;
    let padded = format!("{}{digits}", "0".repeat((cut + 1).saturating_sub(digits.len())));
    let (kept, dropped) = padded.split_at(padded.len() - cut);
    let first = dropped.as_bytes()[0];
    let rest_nonzero = dropped.bytes().skip(1).any(|b| b != b'0');
    // half towards +INF: up in magnitude for a positive value, down for a
    // negative one; or, EVEN, to the neighbour whose last digit is even
    let last_odd = kept.as_bytes().last().map(|d| (d - b'0') % 2 == 1).unwrap_or(false);
    let tie_up = if even { last_odd } else { !negative };
    let up = first > b'5' || (first == b'5' && (rest_nonzero || tie_up));
    let mut out: Vec<u8> = kept.bytes().collect();
    if up {
        let mut i = out.len();
        loop {
            if i == 0 {
                out.insert(0, b'1');
                break;
            }
            i -= 1;
            if out[i] == b'9' {
                out[i] = b'0';
            } else {
                out[i] += 1;
                break;
            }
        }
    }
    let kept = String::from_utf8(out).expect("ASCII digits");
    let magnitude: f64 = format!("{kept}e{}", -p).parse().expect("a digit string with an exponent");
    if negative {
        -magnitude
    } else {
        magnitude
    }
}

/// F&O 4.0 fn:round's $mode (spec:fn-40#func-round “fn:round”), the
/// engine's %ROUND-MODE: the four directed modes, then the five that differ
/// only on an exact half (cl plan-0353 G1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundMode {
    Floor,
    Ceiling,
    TowardZero,
    AwayFromZero,
    HalfToFloor,
    HalfToCeiling,
    HalfTowardZero,
    HalfAwayFromZero,
    HalfToEven,
}

impl RoundMode {
    /// The mode a $mode string names.
    pub fn parse(s: &str) -> Option<RoundMode> {
        Some(match s {
            "floor" => RoundMode::Floor,
            "ceiling" => RoundMode::Ceiling,
            "toward-zero" => RoundMode::TowardZero,
            "away-from-zero" => RoundMode::AwayFromZero,
            "half-to-floor" => RoundMode::HalfToFloor,
            "half-to-ceiling" => RoundMode::HalfToCeiling,
            "half-toward-zero" => RoundMode::HalfTowardZero,
            "half-away-from-zero" => RoundMode::HalfAwayFromZero,
            "half-to-even" => RoundMode::HalfToEven,
            _ => return None,
        })
    }

    /// %ROUND-SCALED as a decision on the magnitude: is a value of sign
    /// NEGATIVE, whose dropped part is NONZERO and stands HALF to one half
    /// of the kept unit, rounded away from zero (its kept digits' last one
    /// LAST_ODD)?
    fn away(self, negative: bool, nonzero: bool, half: std::cmp::Ordering, last_odd: bool) -> bool {
        use std::cmp::Ordering::*;
        match self {
            RoundMode::Floor => negative && nonzero,
            RoundMode::Ceiling => !negative && nonzero,
            RoundMode::TowardZero => false,
            RoundMode::AwayFromZero => nonzero,
            _ if half == Greater => true,
            _ if half == Less => false,
            RoundMode::HalfToFloor => negative,
            RoundMode::HalfToCeiling => !negative,
            RoundMode::HalfTowardZero => false,
            RoundMode::HalfAwayFromZero => true,
            RoundMode::HalfToEven => last_odd,
        }
    }
}

/// D rounded to P decimal places under MODE, exactly (the engine's rational
/// branch of FN:|round|, %ROUND-SCALED).
fn round_decimal_mode(d: &crate::value::Decimal, p: i64, mode: RoundMode) -> crate::value::Decimal {
    let scale = d.scale as i64;
    if p >= scale {
        return d.clone();
    }
    let m = Int::pow10((scale - p) as u32);
    let (q, r) = d.unscaled.div_rem(&m).expect("m > 0");
    let twice = r.abs().add(&r.abs());
    let half = if twice.sub(&m).is_zero() {
        std::cmp::Ordering::Equal
    } else if twice.sub(&m).is_negative() {
        std::cmp::Ordering::Less
    } else {
        std::cmp::Ordering::Greater
    };
    let last_odd = !q.div_rem(&Int::from(2)).expect("2 > 0").1.is_zero();
    let negative = d.unscaled.is_negative();
    let q = if mode.away(negative, !r.is_zero(), half, last_odd) { q.add(&Int::from(if negative { -1 } else { 1 })) } else { q };
    if p >= 0 {
        crate::value::Decimal { unscaled: q, scale: p as u32 }.normalized()
    } else {
        crate::value::Decimal { unscaled: q.mul(&Int::pow10((-p) as u32)), scale: 0 }
    }
}

/// X rounded at its exact value to a multiple of 10^−P under MODE, as
/// [`round_double_exact`] rounds it for the two half rules it has.
fn round_double_mode(x: f64, p: i64, mode: RoundMode) -> f64 {
    const PLACES: i64 = 1100;
    if !x.is_finite() || x == 0.0 || p >= PLACES {
        return x;
    }
    let negative = x < 0.0;
    let exact = format!("{:.1100}", x.abs());
    let digits: String = exact.chars().filter(|c| *c != '.').collect();
    let cut = (PLACES - p) as usize;
    let padded = format!("{}{digits}", "0".repeat((cut + 1).saturating_sub(digits.len())));
    let (kept, dropped) = padded.split_at(padded.len() - cut);
    let first = dropped.as_bytes()[0];
    let rest_nonzero = dropped.bytes().skip(1).any(|b| b != b'0');
    let half = match first.cmp(&b'5') {
        std::cmp::Ordering::Equal if rest_nonzero => std::cmp::Ordering::Greater,
        o => o,
    };
    let nonzero = first != b'0' || rest_nonzero;
    let last_odd = kept.as_bytes().last().map(|d| (d - b'0') % 2 == 1).unwrap_or(false);
    let mut out: Vec<u8> = kept.bytes().collect();
    if mode.away(negative, nonzero, half, last_odd) {
        let mut i = out.len();
        loop {
            if i == 0 {
                out.insert(0, b'1');
                break;
            }
            i -= 1;
            if out[i] == b'9' {
                out[i] = b'0';
            } else {
                out[i] += 1;
                break;
            }
        }
    }
    let kept = String::from_utf8(out).expect("ASCII digits");
    let magnitude: f64 = format!("{kept}e{}", -p).parse().expect("a digit string with an exponent");
    if negative {
        -magnitude
    } else {
        magnitude
    }
}

/// F&O 4.0 fn:round#3 (spec:fn-40#func-round “fn:round”): `$precision as
/// xs:integer? (:default-on-empty:) := 0', `$mode as enum('floor', …)?
/// (:default-on-empty:)', the engine's FN:|round| with a mode: an absent
/// mode is the 3.1 rule ([`fn_round_body`]); a mode not among the nine is
/// XPTY0004; |precision| past 300 answers %ROUND-HUGE-PRECISION's value (the
/// operand itself for a positive one, a zero of its type and sign for a
/// negative one) — cl plan-0353 G1.
pub fn fn_round_mode_body<'d>(arg: &[Item<'_>], precision: Option<&[Item<'_>]>, mode: Option<&[Item<'_>]>) -> XdmResult<Seq<'d>> {
    let precision = precision.filter(|p| !p.is_empty());
    let mode = match mode {
        None | Some([]) => return fn_round_body(arg, precision),
        Some([one]) => match one.atomize()? {
            AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) => {
                RoundMode::parse(&s).ok_or_else(|| XdmError::new("XPTY0004", format!("fn:round: $mode {s:?} is not one of the nine rounding modes")))?
            }
            a => return Err(XdmError::new("XPTY0004", format!("fn:round: an {} $mode is not a rounding mode", a.type_name()))),
        },
        Some(_) => return Err(XdmError::new("XPTY0004", "fn:round: the mode must be at most one string")),
    };
    let p: i64 = match precision {
        None => 0,
        Some([one]) => match one.atomize()? {
            AtomicValue::Integer(i) => i.to_i64().unwrap_or(if i.is_negative() { i64::MIN } else { i64::MAX }),
            a => return Err(XdmError::new("XPTY0004", format!("fn:round: an {} precision is not an xs:integer", a.type_name()))),
        },
        Some(_) => return Err(XdmError::new("XPTY0004", "fn:round: the precision must be exactly one xs:integer")),
    };
    let v = match arg {
        [] => return Ok(Vec::new()),
        [one] => one.atomize()?,
        _ => return Err(XdmError::new("XPTY0004", "fn:round: a sequence of more than one item")),
    };
    let huge = !(-300..=300).contains(&p);
    let zero_of = |negative: bool| if negative { -0.0 } else { 0.0 };
    match v {
        AtomicValue::Integer(i) if p >= 0 => Ok(big_integer(i)),
        AtomicValue::Integer(_) if huge => Ok(integer(0)),
        AtomicValue::Integer(i) => {
            // P < 0: the result is at scale 0, an integer
            Ok(big_integer(round_decimal_mode(&crate::value::Decimal::from_int(&i), p, mode).unscaled))
        }
        AtomicValue::Decimal(_) if huge && p < 0 => Ok(decimal_of(crate::value::Decimal::from_integer(0))),
        AtomicValue::Decimal(d) if huge => Ok(decimal_of(d)),
        AtomicValue::Decimal(d) => Ok(decimal_of(round_decimal_mode(&d, p, mode))),
        AtomicValue::Double(x) => Ok(double(if huge { if p < 0 { zero_of(x < 0.0 || (x == 0.0 && x.is_sign_negative())) } else { x } } else { round_double_mode(x, p, mode) })),
        AtomicValue::Float(x) => {
            let x = x as f64;
            let r = if huge { if p < 0 { zero_of(x.is_sign_negative()) } else { x } } else { round_double_mode(x, p, mode) };
            Ok(vec![Item::Atomic(AtomicValue::Float(r as f32))])
        }
        AtomicValue::UntypedAtomic(s) => {
            let x = untyped_to_double(&s)?;
            Ok(double(if huge { if p < 0 { zero_of(x.is_sign_negative()) } else { x } } else { round_double_mode(x, p, mode) }))
        }
        a => Err(XdmError::new("XPTY0004", format!("fn:round: an {} is not numeric", a.type_name()))),
    }
}

/// fn:sum (F&O 3.1 §14.4.5): untypedAtomic as xs:double, then op:numeric-add
/// left to right — integers stay integers, a decimal keeps the sum exact,
/// a double makes it a double. Empty is the integer 0.
pub fn fn_sum<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:sum#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_sum_body(&seq)
}

/// [`fn_sum`]'s body: its arguments converted — the compiled tier's by [`fn_sum`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_sum_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    // xs:integer items added in i64 while they fit (cl plan-0645): an
    // addition through `arith' was a sequence an item; the first item of
    // another type, or a sum past i64, goes on by the general rule from
    // the sum so far
    let mut small: i64 = 0;
    let mut k = 0;
    while let Some(item) = seq.get(k) {
        let next = match item {
            Item::Atomic(AtomicValue::Integer(Int::Small(i)) | AtomicValue::DerivedInteger(Int::Small(i), _)) => small.checked_add(*i),
            _ => None,
        };
        match next {
            Some(s) => small = s,
            None => break,
        }
        k += 1;
    }
    let mut acc: Seq<'d> = integer(small);
    for item in &seq[k..] {
        let v = match item.atomize()? {
            // cast, FORG0001 when it is no double — not NaN (plan-0151; cl's
            // %CAST-UNTYPED-FOR-AGGREGATE, as fn:avg, fn:min and fn:max read it)
            AtomicValue::UntypedAtomic(s) => AtomicValue::Double(untyped_to_double(&s)?),
            a if is_numeric(&a) => a,
            _ => return Err(XdmError::new("FORG0006", "fn:sum over a non-numeric value")),
        };
        acc = arith(&acc, &[Item::Atomic(v)], Arith::Add, false)?;
    }
    Ok(acc)
}

pub fn fn_string_length<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:string-length#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_string_length_body(&seq)
}

/// [`fn_string_length`]'s body: its arguments converted — the compiled tier's by [`fn_string_length`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_string_length_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let s = fn_string_body(seq)?;
    Ok(integer(s[0].string_value()?.chars().count() as i64))
}

/// A double's XPath string form, for the emitted code's convenience.
pub fn double_string(x: f64) -> String {
    format_double(x)
}

// ---- result construction -------------------------------------------

/// `xsl:value-of`: the items' string values joined with SEP as one text
/// node.
pub fn value_of(out: &mut Builder, seq: &[Item<'_>], sep: &str) -> XdmResult<()> {
    out.text(&simple_content(seq, sep)?);
    Ok(())
}

/// Simple content keeping only the FIRST item once zero-length text nodes
/// are discarded and adjacent ones merged — the engine's order for a 1.0
/// xsl:value-of with no separator (XSLT 3.0 §11.4.3) and a 1.0 attribute
/// value template (§5.6.1).
pub fn simple_content_first(seq: &[Item<'_>]) -> XdmResult<String> {
    let mut first: Vec<Item<'_>> = Vec::new();
    for item in seq {
        match item.as_node() {
            Some(n) if n.kind() == NodeKind::Text => {
                if n.value().unwrap_or("").is_empty() {
                    continue;
                }
                match first.last() {
                    None => first.push(item.clone()),
                    Some(prev) if prev.as_node().map(|p| p.kind() == NodeKind::Text).unwrap_or(false) => {
                        first.push(item.clone())
                    }
                    Some(_) => break,
                }
            }
            _ => {
                if first.is_empty() {
                    first.push(item.clone());
                }
                break;
            }
        }
    }
    simple_content(&first, "")
}

/// A COMPUTED attribute name (XSLT 3.0 §11.3): a lexical QName
/// (XTDE0850), not `xmlns` (XTDE0855), its prefix resolved against the
/// stylesheet's bindings (XTDE0860 when unbound; `xml` is always bound).
/// Unprefixed, it is in NO namespace — the default element namespace
/// never applies to an attribute.
pub fn attribute_name(name: &str, bindings: &[(&'static str, &'static str)]) -> XdmResult<QName> {
    // the kernel's one NCName (value.rs, XML 1.0 Fifth Edition); this
    // and element_name kept private approximations until step 47
    let ncname = is_ncname;
    let (prefix, local) = match name.split_once(':') {
        Some((p, l)) => (Some(p), l),
        None => (None, name),
    };
    if !ncname(local) || prefix.map(|p| !ncname(p)).unwrap_or(false) {
        return Err(XdmError::new("XTDE0850", format!("`{name}` is not a lexical QName")));
    }
    if prefix.is_none() && local == "xmlns" {
        return Err(XdmError::new("XTDE0855", "an attribute may not be named xmlns"));
    }
    let uri = match prefix {
        None => None,
        Some("xml") => Some("http://www.w3.org/XML/1998/namespace"),
        Some(p) => match bindings.iter().find(|(bp, _)| *bp == p) {
            Some((_, uri)) => Some(*uri),
            None => return Err(XdmError::new("XTDE0860", format!("no namespace binding for the prefix `{p}`"))),
        },
    };
    Ok(QName::new(uri, uri.and(prefix), local))
}

/// One judgment at two doors (the engine's REFUSE-XMLNS-NAMESPACE-URI):
/// the namespace an xsl:element (XTDE0835) or xsl:attribute (XTDE0865)
/// computed is the reserved xmlns namespace. xsl:namespace's own door,
/// XTDE0905, is checked in xsl_namespace.
fn refuse_xmlns_namespace(namespace: Option<&str>, instruction: &str, code: &str) -> XdmResult<()> {
    if namespace == Some("http://www.w3.org/2000/xmlns/") {
        return Err(XdmError::new(code, format!("{instruction}: the reserved xmlns namespace URI cannot be used")));
    }
    Ok(())
}

thread_local! {
    /// The engine's *SYNTHESISED-NS-COUNTER*: `ns<n>` prefixes invented for
    /// an unprefixed xsl:attribute name in a namespace, numbered per
    /// TRANSFORMATION in the order asked (reset by `synthesised_ns_reset`).
    static SYNTHESISED_NS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Forget the invented prefixes — the start of a transformation, as the
/// engine's CALL-WITH-TRANSFORM-SCOPE binds its counter to 0.
pub fn synthesised_ns_reset() {
    SYNTHESISED_NS.with(|c| c.set(0));
}

/// xsl:attribute's name WITH a `namespace` attribute (XSLT 3.0 §11.3), as
/// the engine's EXEC-XSL-ATTRIBUTE computes it: NAME must be a lexical
/// QName (XTDE0850); the namespace attribute WINS over the prefix's own
/// binding, and a zero-length one means no namespace — a prefix is then
/// dropped; an unprefixed name in a namespace gets an invented `ns<n>`
/// prefix (a namespaced attribute must carry one). A conflict with the
/// element's own bindings is not this function's: namespace fixup renames
/// it when the element closes (Builder::end_element, §5.7.3). The reserved
/// xmlns namespace is XTDE0865, first (§11.3: "It is a dynamic error if
/// the effective value of the namespace attribute is not in the lexical
/// space of the xs:anyURI datatype or if it is the string
/// http://www.w3.org/2000/xmlns/"; namespace-2623, plan-0055 D2).
pub fn attribute_name_ns(name: &str, namespace: &str) -> XdmResult<QName> {
    refuse_xmlns_namespace(Some(namespace), "xsl:attribute", "XTDE0865")?;
    let (prefix, local) = match name.split_once(':') {
        Some((p, l)) => (Some(p), l),
        None => (None, name),
    };
    if !is_ncname(local) || prefix.is_some_and(|p| !is_ncname(p)) {
        return Err(XdmError::new("XTDE0850", format!("`{name}` is not a lexical QName")));
    }
    if namespace.is_empty() {
        return Ok(QName::new(None, None, local));
    }
    let prefix = match prefix {
        Some(p) => p.to_string(),
        None => format!("ns{}", SYNTHESISED_NS.with(|c| { c.set(c.get() + 1); c.get() })),
    };
    Ok(QName::new(Some(namespace), Some(&prefix), local))
}

/// `xsl:copy-of` / `xsl:sequence` of nodes into the result: a deep copy.
/// `xsl:sequence`: its items into OUT (XSLT 3.0 §5.7.1/§5.7.2). At the top
/// level of a sequence under construction every item is kept AS ITSELF —
/// an existing node by identity, an atomic as an atomic. In content, a node
/// is copied as `xsl:copy-of` copies it and adjacent atomic values become
/// one text node joined by single spaces.
pub fn sequence(out: &mut Builder, items: &[Item<'_>]) {
    for item in items {
        match item {
            Item::Atomic(a) => {
                out.atomic(a);
            }
            Item::Function(f) => {
                out.function_item(f);
            }
            Item::Map(_) | Item::Array(_) => unreachable!("the compiled tier builds no maps or arrays: the printer refuses the :persists heads"),
            Item::Node(n) => {
                if out.at_sequence_top() {
                    out.existing_node(*n);
                } else {
                    copy_content_node(out, *n);
                }
            }
        }
    }
}

/// XSLT 3.0 §8.4.2, the definition, verbatim: "An item is vacuous if it
/// is one of the following: a zero-length text node; a document node with
/// no children; an atomic value which, on casting to xs:string, produces
/// a zero-length string; or (when XPath 3.1 is supported) an array which
/// on flattening using the array:flatten function produces either an
/// empty sequence or a sequence consisting entirely of vacuous items."
/// NARROWER than xsl:where-populated's `populated': an EMPTY ELEMENT is
/// not vacuous, nor is an element whose only content is a zero-length
/// text node. (No arrays here: this kernel's Item is a node or an atomic.)
pub fn is_vacuous(item: &Item<'_>) -> bool {
    match item {
        Item::Node(n) => match n.kind() {
            NodeKind::Text => n.value().map(|v| v.is_empty()).unwrap_or(true),
            NodeKind::Document => n.children().next().is_none(),
            _ => false,
        },
        Item::Atomic(a) => a.string_value().is_empty(),
        Item::Function(_) | Item::Map(_) => false,
        Item::Array(a) => a.iter().all(|m| m.iter().all(is_vacuous)),
    }
}

/// One ORDINARY instruction's contribution to XSLT 3.0 §8.4.4's R, with the
/// algorithm's own words for what happens around it: "The results of the
/// evaluation are appended to R, in order. When a non-vacuous item is
/// about to be appended to R, and F is false, then before appending the
/// item ... any xsl:on-non-empty instructions in L are evaluated, in
/// order, and their results are appended to R. F is set to true."
///
/// The interleaving is why this takes the pending list: the flush happens
/// BEFORE the first non-vacuous item of this instruction, not after the
/// instruction.
pub fn cc_ordinary<'d>(
    result: &mut Seq<'d>,
    pending: &mut Vec<&dyn Fn() -> XdmResult<Seq<'d>>>,
    flag: &mut bool,
    items: Seq<'d>,
) -> XdmResult<()> {
    for item in items {
        if !*flag && !is_vacuous(&item) {
            for p in std::mem::take(pending) {
                result.extend(p()?);
            }
            *flag = true;
        }
        result.push(item);
    }
    Ok(())
}

/// `xsl:copy-of`: every node COPIED, a sequence's top level included (a
/// copy is a new node), atomic values as `sequence` places them.
pub fn copy_of(out: &mut Builder, items: &[Item<'_>]) {
    for item in items {
        match item {
            Item::Atomic(a) => {
                out.atomic(a);
            }
            Item::Function(f) => {
                out.function_item(f);
            }
            Item::Map(_) | Item::Array(_) => unreachable!("the compiled tier builds no maps or arrays: the printer refuses the :persists heads"),
            Item::Node(n) => copy_content_node(out, *n),
        }
    }
}

/// A node copied into content as `xsl:copy-of` copies it: a document node
/// by its children, an element with EVERY namespace in scope on it (XSLT 3.0 §11.9.1,
/// copy-namespaces="yes" — not only the declarations written on it), and
/// the rest as `copy_node` copies them.
pub fn copy_content_node(out: &mut Builder, node: NodeRef<'_>) {
    match node.kind() {
        // In content a document node's copy is its children; as an item of
        // a sequence it is a new document node (copy-4303).
        NodeKind::Document => {
            let opened = out.start_document_of(node);
            if !opened {
                out.begin_item();
            }
            for c in node.children() {
                copy_content_node(out, c);
            }
            if opened {
                out.end_document();
            } else {
                out.end_item();
            }
        }
        NodeKind::Element => {
            out.start_element(node.name().expect("named").clone());
            for (prefix, uri) in node.in_scope_namespaces() {
                if !uri.is_empty() {
                    out.namespace(&prefix, &uri);
                }
            }
            for a in node.attributes() {
                out.attribute(a.name().expect("named").clone(), a.value().unwrap_or(""));
            }
            for c in node.children() {
                copy_node(out, c);
            }
            out.end_element();
        }
        _ => copy_node(out, node),
    }
}

pub fn copy_node(out: &mut Builder, node: NodeRef<'_>) {
    // the source's depth on a worklist, not the stack (cl plan-0637: the
    // recursion died at 26,035 nested elements natively)
    let _ = node.walk::<std::convert::Infallible>(|v| {
        Ok(match v {
            Visit::Enter(n) => copy_entered(out, n),
            Visit::Leave(n) => {
                if n.kind() == NodeKind::Element {
                    out.end_element();
                }
                false
            }
        })
    });
}

/// [`copy_node`]'s work on entering NODE, before its children: whether
/// they are copied.
fn copy_entered(out: &mut Builder, node: NodeRef<'_>) -> bool {
    match node.kind() {
        NodeKind::Document => true,
        NodeKind::Element => {
            out.start_element(node.name().expect("named").clone());
            // Namespace declarations travel with a copied element
            // (copy-0601: the engine keeps xmlns:rose on <pink>). An
            // undeclaration (`xmlns=""`) is not a namespace node — none has
            // an empty URI — and a name in no namespace says as much by
            // itself; any other travels, for without it the copy would have
            // a namespace the original has not (namespace-3001).
            let unprefixed = node.name().is_some_and(|n| n.prefix.as_deref().unwrap_or("").is_empty());
            for (prefix, uri) in node.namespace_declarations() {
                if !uri.is_empty() || !prefix.is_empty() || !unprefixed {
                    out.namespace(prefix, uri);
                }
            }
            for a in node.attributes() {
                out.attribute(a.name().expect("named").clone(), a.value().unwrap_or(""));
            }
            true
        }
        NodeKind::Attribute => {
            out.attribute(node.name().expect("named").clone(), node.value().unwrap_or(""));
            false
        }
        NodeKind::Text => {
            // the characters whose escaping was disabled keep the property
            // in the copy (XSLT 3.0 §26.2; a temporary tree's builder
            // drops it: cl plan-0628)
            let text = node.value().unwrap_or("");
            let was = out.disables_escaping();
            let mut at = 0;
            for (start, end) in node.escaping_disabled() {
                out.text(&text[at..start]);
                out.set_disable_escaping(true);
                out.text(&text[start..end]);
                out.set_disable_escaping(was);
                at = end;
            }
            out.text(&text[at..]);
            false
        }
        NodeKind::Comment => {
            out.comment(node.value().unwrap_or(""));
            false
        }
        // a namespace node copied is the binding on the element being
        // built (XSLT 3.0 §11.9.2)
        NodeKind::Namespace => {
            out.namespace(&node.name().map(|n| n.local.to_string()).unwrap_or_default(), node.value().unwrap_or(""));
            false
        }
        NodeKind::ProcessingInstruction => {
            out.processing_instruction(&node.name().map(|n| n.local.to_string()).unwrap_or_default(), node.value().unwrap_or(""));
            false
        }
    }
}

/// The name for `xsl:element` (XSLT 3.0 §11.2): NAME is the computed
/// lexical QName, NAMESPACE the computed namespace if the instruction gave
/// one, BINDINGS the namespaces in scope ON THE INSTRUCTION (a prefix is
/// resolved there, never against the source), and DEFAULT the in-scope
/// default element namespace, which is a fallback for an UNPREFIXED name
/// only. XTDE0820 for a name that is not a lexical QName, XTDE0830 for a
/// prefix nothing binds; XTDE0835 for the reserved xmlns namespace, first,
/// as the engine's EXEC-XSL-ELEMENT asks it (§11.2: "It is a dynamic
/// error if the effective value of the namespace attribute is not in the
/// lexical space of the xs:anyURI datatype or if it is the string
/// http://www.w3.org/2000/xmlns/" — the lexical half is vacuous for an XSD
/// 1.1 anyURI; namespace-2621, plan-0055 D2).
pub fn element_name(
    name: &str,
    namespace: Option<&str>,
    bindings: &[(&'static str, &'static str)],
    default: Option<&'static str>,
) -> XdmResult<QName> {
    refuse_xmlns_namespace(namespace, "xsl:element", "XTDE0835")?;
    let (prefix, local) = match name.split_once(':') {
        Some((p, l)) => (Some(p), l),
        None => (None, name),
    };
    // Both parts must be NCNames (XML Names §3): a letter or `_` first,
    // then letters, digits, `.`, `-`, `_`. Without this an effective name
    // like "this is a string" was built into the result instead of raising
    // (namespace-3103).
    // the kernel's one NCName (value.rs, XML 1.0 Fifth Edition); this
    // and element_name kept private approximations until step 47
    let ncname = is_ncname;
    if !ncname(local) || prefix.map(|p| !ncname(p)).unwrap_or(false) {
        return Err(XdmError::new("XTDE0820", format!("`{name}` is not a lexical QName")));
    }
    let uri = match (namespace, prefix) {
        // An explicit namespace wins, prefix or not.
        (Some(ns), _) if !ns.is_empty() => Some(ns.to_string()),
        (Some(_), _) => None,
        // xml is bound whether declared or not, as for attribute_name and
        // the engine's COMPUTED-NAME-NAMESPACE (probe p44 c08).
        (None, Some("xml")) => Some("http://www.w3.org/XML/1998/namespace".to_string()),
        (None, Some(p)) => match bindings.iter().find(|(bp, _)| *bp == p) {
            Some((_, uri)) => Some((*uri).to_string()),
            None => {
                return Err(XdmError::new(
                    "XTDE0830",
                    format!("no namespace binding for the prefix `{p}`"),
                ))
            }
        },
        (None, None) => default.map(|d| d.to_string()),
    };
    // A prefix with NO namespace is dropped (XSLT 3.0 §11.2's fixup rule, the
    // engine's EXEC-XSL-ELEMENT): `name="p:e" namespace=""` is `e` in no
    // namespace. The prefix was kept until step 43 (XSLT30TS
    // namespace-0802, reached once xsl:attribute namespace= opened).
    let prefix = if uri.is_some() { prefix } else { None };
    Ok(QName::new(uri.as_deref(), prefix, local))
}

/// `xsl:copy` of NODE: the node itself, SHALLOW — an element opens (its
/// namespaces copied when COPY_NAMESPACES) and the caller writes the
/// content and closes it; everything else is copied whole and the caller
/// writes nothing. Returns whether an element was opened (XSLT 3.0 §11.9).
pub fn copy_shallow(out: &mut Builder, node: NodeRef<'_>, copy_namespaces: bool) -> bool {
    match node.kind() {
        NodeKind::Element => {
            out.start_element(node.name().expect("an element has a name").clone());
            if copy_namespaces {
                // The namespace NODES, which are every binding in scope —
                // not only those written here (namespace-0905).
                for (prefix, uri) in node.in_scope_namespaces() {
                    if !uri.is_empty() {
                        out.namespace(&prefix, &uri);
                    }
                }
            }
            true
        }
        // A document node copies as nothing: its CONTENT is the result.
        NodeKind::Document => false,
        _ => {
            copy_node(out, node);
            false
        }
    }
}

/// The variable naming the directory a generated crate's files are under.
pub const CORPUS_ROOT_VAR: &str = "XDM_CORPUS_ROOT";

/// The file REL names below the corpus root the runner is given
/// (XDM_CORPUS_ROOT): a generated crate prints every file it names as
/// `rt::corpus_path("REL")`, never as the absolute path of the host it was
/// printed on, so it is the same text everywhere and answers wherever the
/// corpus is (cl plan-0050 S5). Resolved once per distinct REL and
/// interned, so it stands where a string literal stood. With the variable
/// unset the path names it, and reading it fails (FODC0002) saying so.
pub fn corpus_path(rel: &'static str) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static ROOT: OnceLock<String> = OnceLock::new();
    static PATHS: Mutex<Option<HashMap<&'static str, &'static str>>> = Mutex::new(None);
    // Canonical, as the runner makes its source's path: a root reached
    // through a symbolic link (/tmp is /private/tmp on macOS) would
    // otherwise name one file two ways, and fn:document's pool would hold
    // it twice (XSLT30TS document-0203, cl plan-0050 H3).
    // the variable through the host's environment, its canonical form
    // through the host's resolver (cl plan-0559)
    let root = ROOT.get_or_init(|| match crate::host::var(CORPUS_ROOT_VAR) {
        Some(r) if !r.is_empty() => crate::host::canonical(&r).unwrap_or(r).trim_end_matches('/').to_string(),
        _ => format!("<{CORPUS_ROOT_VAR} unset>"),
    });
    let mut paths = PATHS.lock().unwrap_or_else(|e| e.into_inner());
    *paths.get_or_insert_with(HashMap::new).entry(rel).or_insert_with(|| {
        let joined: &'static str = Box::leak(format!("{root}/{rel}").into_boxed_str());
        joined
    })
}

/// The document at PATH, read through the host's resolver and parsed into
/// ARENA — `xsl:source-document` (XSLT 3.0 §18.1). FODC0002 when it cannot
/// be read or parsed.
pub fn load_document<'d>(path: &str, arena: &'d crate::arena::TreeArena) -> XdmResult<&'d Document> {
    let text = crate::host::read_text(path).map_err(|e| XdmError::new("FODC0002", format!("cannot read {path}: {e}")))?;
    Ok(arena.alloc(Document::parse_at(&text, path)?))
}

/// The documents one transformation has retrieved, by the RESOLVED location
/// they were read from (the same relative URI asked from two bases is two
/// documents): F&O 3.1 §14.6.1, "Two calls on this function return the same
/// document node if the same URI Reference … is supplied to both calls".
pub type DocumentPool<'d> = std::cell::RefCell<Vec<(String, &'d Document)>>;

/// `fn:document(URIS)` (XSLT 3.0 §20.1): a string's URI resolved against
/// BASE (the static base — the stylesheet's directory); a NODE's "against
/// the base URI of the node that contained it", so `<a/>` — the empty
/// relative reference — is that node's own document (RFC 3986 §5.2, and
/// the same URI is the same document, F&O 3.1 §14.6.1; XSLT30TS
/// document-1102). A node whose document has no base URI (a tree built by
/// the transformation) falls back to BASE. Each document is retrieved once
/// per transformation and handed to STRIP — every source tree gets the
/// stylesheet's whitespace stripping (XSLT 3.0 §4.3), not only the principal one.
/// An empty sequence answers empty; a URI that cannot be read is FODC0002.
pub fn document<'d>(
    arena: &'d crate::arena::TreeArena,
    pool: &DocumentPool<'d>,
    uris: &[Item<'d>],
    base: &str,
    strip: impl Fn(&'d Document) -> &'d Document,
) -> XdmResult<Seq<'d>> {
    let mut out: Seq<'d> = Vec::new();
    for item in uris {
        let uri = item.string_value()?;
        let node_base = match item {
            Item::Node(n) => n.document().base_uri.as_deref(),
            Item::Atomic(_) | Item::Function(_) | Item::Map(_) | Item::Array(_) => None,
        };
        let path = match node_base {
            Some(_) if uri.is_empty() => {
                if let Item::Node(n) = item {
                    out.push(Item::Node(n.document().root_ref()));
                }
                continue;
            }
            Some(file) => resolve_against(file.rsplit_once('/').map(|(dir, _)| dir).unwrap_or(""), &uri),
            None => resolve_against(base, &uri),
        };
        if let Some((_, doc)) = pool.borrow().iter().find(|(p, _)| *p == path) {
            out.push(Item::Node(doc.root_ref()));
            continue;
        }
        let text = crate::host::read_text(&path).map_err(|e| XdmError::new("FODC0002", format!("fn:document: cannot open {uri} (resolved to {path}): {e}")))?;
        let doc = strip(arena.alloc(Document::parse_at(&text, &path)?));
        pool.borrow_mut().push((path, doc));
        out.push(Item::Node(doc.root_ref()));
    }
    Ok(out)
}

/// fn:doc's URIS with an EMPTY string replaced by FILE: the empty relative
/// reference is the base URI itself (RFC 3986 §5.2.2), and fn:doc's base
/// is the static base, the stylesheet module's file. The BASE the printer
/// hands `document` is that file's directory, so a computed "" names the
/// file here (XSLT30TS use-when-0406: `doc-available($v)` with $v's string
/// value "" is true on the engine's side). A literal '' never reaches this.
pub fn empty_href_to<'d>(uris: &[Item<'d>], file: &str) -> XdmResult<Seq<'d>> {
    uris.iter()
        .map(|item| Ok(if item.string_value()?.is_empty() { Item::Atomic(AtomicValue::string(file)) } else { item.clone() }))
        .collect()
}

/// URI against BASE, for the file-system retrieval this tier does: an
/// absolute path or a `file:` URI stands alone, anything else hangs under
/// BASE's directory.
fn resolve_against(base: &str, uri: &str) -> String {
    if uri.starts_with('/') {
        return uri.to_string();
    }
    if let Some(rest) = uri.strip_prefix("file://") {
        return rest.to_string();
    }
    if base.is_empty() {
        return uri.to_string();
    }
    let dir = base.trim_end_matches('/');
    format!("{dir}/{uri}")
}

/// Does the best-matching rule for an element NAME strip its whitespace-only
/// text? Ties go to the later declaration.
pub fn strips(rules: &[StripRule], name: Option<&QName>) -> bool {
    let mut best: Option<&StripRule> = None;
    for r in rules {
        if r.test.matches(name) && best.map(|b| r.priority >= b.priority).unwrap_or(true) {
            best = Some(r);
        }
    }
    best.map(|r| r.strip).unwrap_or(false)
}

/// One `xsl:strip-space` / `xsl:preserve-space` rule: whether to strip,
/// the element name test it applies to, and its priority.
#[derive(Clone)]
pub struct StripRule {
    pub strip: bool,
    pub test: NameTest,
    pub priority: f64,
}

/// SOURCE with whitespace-only text nodes stripped per RULES, into ARENA
/// (XSLT 3.0 §4.4.2, the engine's STRIP-SOURCE-TREE): a text node goes iff
/// it is whitespace-only, its PARENT element's best-matching rule says
/// strip, and no ancestor carries `xml:space="preserve"`. Ties go to the
/// later declaration, as the engine's list order has it.
pub fn strip_space<'d>(source: &Document, rules: &[StripRule], arena: &'d crate::arena::TreeArena) -> &'d Document {
    // each open element's (preserving, strips): whether an ancestor-or-self
    // carries xml:space="preserve", and whether its whitespace-only text
    // children go — kept beside the walk's worklist (cl plan-0637: the
    // recursion died at 23,697 nested elements natively), the document's
    // children copied whole
    fn copy(source: NodeRef<'_>, out: &mut Builder, rules: &[StripRule]) {
        let mut scope: crate::pending::Pending<(bool, bool)> = crate::pending::Pending::new();
        scope.push((false, false));
        let _ = source.walk::<std::convert::Infallible>(|v| {
            let (preserving, strips) = *scope.top().expect("the document's frame");
            Ok(match v {
                Visit::Leave(node) => {
                    if node.kind() == NodeKind::Element {
                        scope.pop();
                        out.end_element();
                    }
                    false
                }
                Visit::Enter(node) => match node.kind() {
                    NodeKind::Document => true,
                    NodeKind::Element => {
                        let name = node.name().expect("an element has a name");
                        out.start_element(name.clone());
                        for (prefix, uri) in node.namespace_declarations() {
                            if !uri.is_empty() {
                                out.namespace(prefix, uri);
                            }
                        }
                        let mut preserving = preserving;
                        for a in node.attributes() {
                            let an = a.name().expect("an attribute has a name");
                            if an.local.as_ref() == "space"
                                && an.namespace.as_deref() == Some("http://www.w3.org/XML/1998/namespace")
                            {
                                preserving = a.value().unwrap_or("") == "preserve";
                            }
                            out.attribute_of_type(an.clone(), a.value().unwrap_or(""), a.attr_type());
                        }
                        scope.push((preserving, !preserving && self::strips(rules, Some(name))));
                        true
                    }
                    NodeKind::Text => {
                        if !(strips && node.value().unwrap_or("").chars().all(|ch| matches!(ch, ' ' | '\t' | '\n' | '\r'))) {
                            out.text(node.value().unwrap_or(""));
                        }
                        false
                    }
                    NodeKind::Comment => {
                        out.comment(node.value().unwrap_or(""));
                        false
                    }
                    NodeKind::ProcessingInstruction => {
                        out.processing_instruction(
                            &node.name().map(|n| n.local.to_string()).unwrap_or_default(),
                            node.value().unwrap_or(""),
                        );
                        false
                    }
                    NodeKind::Attribute | NodeKind::Namespace => false,
                },
            })
        });
    }
    // the XSLT tiers that call this (parked: cl plan-0374) hold no quota,
    // so its build is never refused (cl plan-0469: a refused build is
    // left unfinished, and this answers no error to report it in)
    let mut out = Builder::new();
    copy(source.root_ref(), &mut out, rules);
    // A stripped copy is still that document: it keeps its base URI and its
    // unparsed entities.
    let mut doc = out.finish();
    if let Some(d) = std::rc::Rc::get_mut(&mut doc) {
        d.base_uri = source.base_uri.clone();
        d.unparsed = source.unparsed.clone();
    }
    arena.alloc(doc)
}

/// What a mode does with an item no template matched: `xsl:mode`'s
/// `on-no-match` (XSLT 3.0 §6.6), the engine's APPLY-ON-NO-MATCH.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnNoMatch {
    /// The XSLT 2.0 built-in rules: recurse into children, copy text.
    Default,
    /// Recurse into attributes and children; copy nothing.
    ShallowSkip,
    /// `<xsl:copy><xsl:apply-templates select="@*, node()"/></xsl:copy>`.
    ShallowCopy,
    /// Copy the item whole.
    DeepCopy,
    /// Recurse into element and document children, copying only text.
    TextOnlyCopy,
    /// Nothing — except a document node, whose children are still processed.
    DeepSkip,
    /// XTDE0555.
    Fail,
}

/// The built-in template rules (XSLT 3.0 §6.7) under the mode's
/// `on-no-match` policy. APPLY is the SAME mode's dispatcher, as the
/// engine recurses in the mode it was called in.
pub fn builtin_rule<'d, A>(focus: &Focus<'d>, out: &mut Builder, policy: OnNoMatch, apply: A) -> XdmResult<()>
where
    A: Fn(&[Item<'d>], &mut Builder) -> XdmResult<()>,
{
    let item = focus.context_item()?;
    let node = match item {
        Item::Node(n) => *n,
        Item::Atomic(a) => {
            // A non-node: the text-producing policies copy its string value,
            // the skipping ones produce nothing.
            return match policy {
                OnNoMatch::DeepSkip | OnNoMatch::ShallowSkip => Ok(()),
                OnNoMatch::Fail => Err(XdmError::new("XTDE0555", "no template matched, and the mode says fail")),
                _ => {
                    out.text(&a.string_value());
                    Ok(())
                }
            };
        }
        // A function item under a built-in rule (XSLT 3.0 §6.7): the copying
        // policies add it as itself, text-only-copy asks its string value,
        // which it has none of (FOTY0014).
        Item::Map(_) | Item::Array(_) => unreachable!("the compiled tier builds no maps or arrays: the printer refuses the :persists heads"),
        Item::Function(f) => {
            return match policy {
                OnNoMatch::DeepSkip | OnNoMatch::ShallowSkip => Ok(()),
                OnNoMatch::Fail => Err(XdmError::new("XTDE0555", "no template matched, and the mode says fail")),
                OnNoMatch::TextOnlyCopy => Err(XdmError::new("FOTY0014", "a function item has no string value")),
                _ => {
                    out.function_item(f);
                    Ok(())
                }
            };
        }
    };
    let kids = |n: NodeRef<'d>| -> Seq<'d> { n.children().map(Item::Node).collect() };
    let attrs_and_kids = |n: NodeRef<'d>| -> Seq<'d> {
        n.attributes().map(Item::Node).chain(n.children().map(Item::Node)).collect()
    };
    match policy {
        OnNoMatch::Fail => Err(XdmError::new("XTDE0555", "no template matched, and the mode says fail")),
        OnNoMatch::DeepSkip => {
            if node.kind() == NodeKind::Document {
                apply(&kids(node), out)
            } else {
                Ok(())
            }
        }
        // The built-in copies are xsl:copy-of / xsl:copy (XSLT 3.0 §6.7.2/§6.7.3):
        // an element carries EVERY namespace in scope on it, not only the
        // declarations written on it.
        OnNoMatch::DeepCopy => {
            copy_content_node(out, node);
            Ok(())
        }
        OnNoMatch::ShallowSkip => match node.kind() {
            NodeKind::Document | NodeKind::Element => apply(&attrs_and_kids(node), out),
            _ => Ok(()),
        },
        OnNoMatch::ShallowCopy => match node.kind() {
            NodeKind::Document => apply(&kids(node), out),
            NodeKind::Element => {
                out.start_element(node.name().expect("an element has a name").clone());
                for (prefix, uri) in node.in_scope_namespaces() {
                    if !uri.is_empty() {
                        out.namespace(&prefix, &uri);
                    }
                }
                apply(&attrs_and_kids(node), out)?;
                out.end_element();
                Ok(())
            }
            _ => {
                copy_node(out, node);
                Ok(())
            }
        },
        OnNoMatch::TextOnlyCopy => match node.kind() {
            NodeKind::Document | NodeKind::Element => apply(&kids(node), out),
            NodeKind::Text | NodeKind::Attribute => {
                out.text(node.value().unwrap_or(""));
                Ok(())
            }
            _ => Ok(()),
        },
        OnNoMatch::Default => match node.kind() {
            NodeKind::Document | NodeKind::Element => apply(&kids(node), out),
            NodeKind::Text | NodeKind::Attribute => {
                out.text(node.value().unwrap_or(""));
                Ok(())
            }
            _ => Ok(()),
        },
    }
}

/// The position of NODE among its parent's children that pass TEST, and
/// their count — the focus a pattern's predicate sees (XSLT 3.0 §5.5.3).
pub fn sibling_focus<'d>(node: NodeRef<'d>, test: NameTest) -> Focus<'d> {
    sibling_focus_step(node, StepTest::Name(test))
}

/// The position of NODE among the siblings (or the attributes, on that
/// axis) that pass TEST, and their count — the focus a pattern's predicate
/// sees (XSLT 3.0 §5.5.3).
pub fn sibling_focus_step<'d>(node: NodeRef<'d>, test: StepTest) -> Focus<'d> {
    let mut position = 0;
    let mut size = 0;
    if let Some(parent) = node.parent() {
        let attribute_axis = node.kind() == NodeKind::Attribute;
        let siblings: Vec<NodeRef<'d>> = if attribute_axis {
            parent.attributes().collect()
        } else {
            parent.children().collect()
        };
        let axis = if attribute_axis { StepAxis::Attribute } else { StepAxis::Child };
        for c in siblings {
            if matches_step(c, axis, test) {
                size += 1;
                if c.is_same(&node) {
                    position = size;
                }
            }
        }
    } else {
        position = 1;
        size = 1;
    }
    Focus { item: Some(Item::Node(node)), position, size }
}

/// The item type of an `as=` sequence type, as far as the kernel's own
/// value space reaches. Anything else — a named element test, a date, a
/// map, a function test, a union — is REFUSED by the printer by name, so
/// the census says which to add next rather than this guessing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsItem {
    Item,
    AnyAtomic,
    Str,
    /// A type derived from xs:string by restriction (step 47): xs:token,
    /// xs:NMTOKEN, xs:NCName, … — never StrType::Str, which is `Str`.
    Derived(StrType),
    Boolean,
    Integer,
    Decimal,
    Double,
    Date,
    Time,
    DateTime,
    QName,
    Node,
    Element,
    Attribute,
    Text,
    Comment,
    ProcessingInstruction,
    DocumentNode,
    /// `xs:untypedAtomic` — for `instance of`; the `as=` table never asks.
    UntypedAtomic,
    /// `function(*)`: any function item.
    Function,
    /// xs:duration, xs:dayTimeDuration, xs:yearMonthDuration.
    Duration(crate::duration::DurKind),
    Float,
    AnyUri,
    HexBinary,
    Base64Binary,
    G(crate::gregorian::GKind),
    /// `function(T1, …, Tn) as R`: a function item of arity N. The
    /// parameter and result types are not checked, and no coercion wrapper
    /// is made (XPath 3.1 §3.1.5.3) — a function of the right arity passes
    /// as itself.
    FunctionArity(usize),
}

/// The occurrence indicator of an `as=` sequence type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsCard {
    ExactlyZero,
    ExactlyOne,
    ZeroOrOne,
    ZeroOrMore,
    OneOrMore,
}

impl AsItem {
    fn is_atomic(self) -> bool {
        matches!(
            self,
            AsItem::AnyAtomic
                | AsItem::Str
                | AsItem::Derived(_)
                | AsItem::Boolean
                | AsItem::Integer
                | AsItem::Decimal
                | AsItem::Double
                | AsItem::Date
                | AsItem::Time
                | AsItem::DateTime
                | AsItem::QName
                | AsItem::Duration(_)
                | AsItem::Float
                | AsItem::AnyUri
                | AsItem::HexBinary
                | AsItem::Base64Binary
                | AsItem::G(_)
        )
    }

    fn name(self) -> &'static str {
        match self {
            AsItem::Item => "item()",
            AsItem::AnyAtomic => "xs:anyAtomicType",
            AsItem::Str => "xs:string",
            AsItem::Derived(t) => t.name(),
            AsItem::Boolean => "xs:boolean",
            AsItem::Integer => "xs:integer",
            AsItem::Decimal => "xs:decimal",
            AsItem::Double => "xs:double",
            AsItem::Date => "xs:date",
            AsItem::Time => "xs:time",
            AsItem::DateTime => "xs:dateTime",
            AsItem::QName => "xs:QName",
            AsItem::Node => "node()",
            AsItem::Element => "element()",
            AsItem::Attribute => "attribute()",
            AsItem::Text => "text()",
            AsItem::Comment => "comment()",
            AsItem::ProcessingInstruction => "processing-instruction()",
            AsItem::DocumentNode => "document-node()",
            AsItem::UntypedAtomic => "xs:untypedAtomic",
            AsItem::Function => "function(*)",
            AsItem::FunctionArity(_) => "function(...)",
            AsItem::Duration(k) => k.type_name(),
            AsItem::Float => "xs:float",
            AsItem::AnyUri => "xs:anyURI",
            AsItem::HexBinary => "xs:hexBinary",
            AsItem::Base64Binary => "xs:base64Binary",
            AsItem::G(k) => k.type_name(),
        }
    }

    pub fn accepts(self, item: &Item<'_>) -> bool {
        match (self, item) {
            (AsItem::Item, _) => true,
            (AsItem::Function, Item::Function(_)) => true,
            (AsItem::FunctionArity(n), Item::Function(f)) => f.arity == n,
            // a map or an array is a function (XPath 3.1 §2.5.5.7)
            (AsItem::Function, Item::Map(_) | Item::Array(_)) => true,
            (AsItem::FunctionArity(n), Item::Map(_) | Item::Array(_)) => n == 1,
            (_, Item::Function(_) | Item::Map(_) | Item::Array(_)) => false,
            (_, Item::Node(n)) => matches!(
                (self, n.kind()),
                (AsItem::Node, _)
                    | (AsItem::Element, NodeKind::Element)
                    | (AsItem::Attribute, NodeKind::Attribute)
                    | (AsItem::Text, NodeKind::Text)
                    | (AsItem::Comment, NodeKind::Comment)
                    | (AsItem::ProcessingInstruction, NodeKind::ProcessingInstruction)
                    | (AsItem::DocumentNode, NodeKind::Document)
            ),
            (_, Item::Atomic(a)) => match (self, a) {
                (AsItem::AnyAtomic, _) => true,
                (AsItem::Str, AtomicValue::String(..)) => true,
                // a derived string is an instance of each type it is
                // derived from (xs:ID of xs:NCName, xs:Name, xs:token, …)
                (AsItem::Derived(t), AtomicValue::String(_, u)) => u.derives_from(t),
                (AsItem::Boolean, AtomicValue::Boolean(_)) => true,
                (AsItem::Integer, AtomicValue::Integer(_)) => true,
                // xs:integer is a subtype of xs:decimal, and both are
                // instances of xs:decimal (XDM 3.1 §2.7.4).
                (AsItem::Decimal, AtomicValue::Decimal(_) | AtomicValue::Integer(_)) => true,
                (AsItem::Double, AtomicValue::Double(_)) => true,
                (AsItem::Date, AtomicValue::Date(_)) => true,
                (AsItem::Time, AtomicValue::Time(_)) => true,
                (AsItem::DateTime, AtomicValue::DateTime(_)) => true,
                // No arm casting untypedAtomic to a QName: under the
                // function conversion rules that is XPTY0117 (XPath 3.1
                // §3.1.5.2 — a namespace-sensitive expected type), which
                // AS_CONVERT raises before this check is reached.
                (AsItem::QName, AtomicValue::QName(_)) => true,
                (AsItem::UntypedAtomic, AtomicValue::UntypedAtomic(_)) => true,
                // dayTimeDuration and yearMonthDuration are durations too
                (AsItem::Duration(k), AtomicValue::Duration(d)) => k == crate::duration::DurKind::Duration || d.kind == k,
                (AsItem::Float, AtomicValue::Float(_)) => true,
                (AsItem::AnyUri, AtomicValue::AnyUri(_)) => true,
                (AsItem::HexBinary, AtomicValue::HexBinary(_)) => true,
                (AsItem::Base64Binary, AtomicValue::Base64Binary(_)) => true,
                (AsItem::G(k), AtomicValue::G(l, _)) => k == *l,
                _ => false,
            },
        }
    }
}

/// The function conversion rules for an `as=` sequence type (XPath 3.1
/// §3.1.5.2 as XSLT 3.0 §9.3 / §10.1 apply them), mirroring the engine's
/// COERCE-PARAM-VALUE-FOR-AS: for an ATOMIC expected type the sequence is
/// atomized first (so cardinality counts atomized items), an untypedAtomic
/// is cast to the expected type, and a numeric is promoted to it; then the
/// cardinality is checked; then every item must be an instance of the type.
/// CODE is the error this door reports (XTTE0570 for a variable, XTTE0590
/// for a supplied parameter, XTTE0600 for a default).
pub fn as_convert<'d>(seq: Seq<'d>, item: AsItem, card: AsCard, code: &'static str) -> XdmResult<Seq<'d>> {
    let mut out = seq;
    if item.is_atomic() {
        out = out.into_iter().map(|i| i.atomize().map(Item::Atomic)).collect::<XdmResult<_>>()?;
        out = out
            .into_iter()
            .map(|i| match i {
                Item::Atomic(a) => Item::Atomic(convert_atomic(a, item, code)).clone(),
                other => other,
            })
            .collect();
        // A cast may have failed; report it now. It is the CAST's error,
        // FORG0001, not the conversion's CODE: the function conversion
        // rules cast an untypedAtomic, and a cast that fails is a cast
        // error — SaxonJ-HE 13.0 and the engine say FORG0001 for a
        // template's, a variable's and a function's `as` alike (step 40,
        // probe p42 tas02).
        for i in &out {
            if let Item::Atomic(AtomicValue::UntypedAtomic(u)) = i {
                // xs:QName is namespace-sensitive: the conversion rules do
                // not cast to it at all (XPath 3.1 §3.1.5.2, XPTY0117;
                // SaxonJ-HE 13.0 on probe p43 f01–f10).
                if item == AsItem::QName {
                    return Err(XdmError::new(
                        "XPTY0117",
                        format!("an xs:untypedAtomic \"{u}\" does not convert to the namespace-sensitive xs:QName"),
                    ));
                }
                if item != AsItem::AnyAtomic {
                    return Err(XdmError::new("FORG0001", format!("cannot convert \"{u}\" to {}", item.name())));
                }
            }
        }
    }
    let n = out.len();
    let ok = match card {
        AsCard::ExactlyZero => n == 0,
        AsCard::ExactlyOne => n == 1,
        AsCard::ZeroOrOne => n <= 1,
        AsCard::ZeroOrMore => true,
        AsCard::OneOrMore => n >= 1,
    };
    if !ok {
        return Err(XdmError::new(code, format!("{n} item(s) do not match the required cardinality of {}", item.name())));
    }
    for i in &out {
        if !item.accepts(i) {
            return Err(XdmError::new(code, format!("an item is not an instance of {}", item.name())));
        }
    }
    Ok(out)
}

/// `xs:NMTOKENS(value)`, `xs:IDREFS`, `xs:ENTITIES` — the constructor of a
/// built-in LIST type (F&O 3.1 §18.3; XSD 1.1 Part 2 §3.4.5, §3.4.10,
/// XSD 1.1 Part 2 §3.4.12), whose items are ITEM: the operand atomized, empty staying
/// empty, more than one item XPTY0004; the value must be an xs:string (or
/// a type derived from it) or an xs:untypedAtomic — anything else is
/// XPTY0004, as xs:NMTOKENS(3) is; its white space collapsed and split,
/// each token cast to ITEM; an EMPTY list is FORG0001 (minLength 1). All
/// arbitrated on probe p47 against SaxonJ-HE 13.0, which the engine
/// matches cell for cell.
pub fn cast_list<'d>(seq: Seq<'d>, item: StrType, list: &str) -> XdmResult<Seq<'d>> {
    let atomized: Vec<AtomicValue> = seq.iter().map(|i| i.atomize()).collect::<XdmResult<_>>()?;
    let text = match atomized.as_slice() {
        [] => return Ok(Vec::new()),
        [AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s)] => s.clone(),
        [other] => {
            return Err(XdmError::new(
                "XPTY0004",
                format!("{list}: an {} is not an xs:string or xs:untypedAtomic", other.type_name()),
            ))
        }
        _ => return Err(XdmError::new("XPTY0004", format!("{list}: a constructor takes at most one item"))),
    };
    let tokens = crate::value::collapse_whitespace(&text);
    if tokens.is_empty() {
        return Err(XdmError::new("FORG0001", format!("{list}: \"{text}\" is an empty list")));
    }
    tokens
        .split(' ')
        .map(|t| match item.lexical(t) {
            Some(v) => Ok(Item::Atomic(AtomicValue::String(v.into(), item))),
            None => Err(XdmError::new("FORG0001", format!("{list}: \"{t}\" is not a valid {}", item.name()))),
        })
        .collect()
}

/// `xs:TYPE(value)` — a CONSTRUCTOR function (XPath 3.1 §3.14.4): the
/// operand atomized, an empty sequence staying empty, more than one item
/// XPTY0004, and the single value CAST by the target type's lexical rules
/// (FORG0001 when it does not fit). Unlike the function conversion rules,
/// a constructor casts a STRING too — `xs:integer("42")` is 42.
pub fn cast<'d>(seq: Seq<'d>, item: AsItem) -> XdmResult<Seq<'d>> {
    let atomized: Vec<AtomicValue> = seq.iter().map(|i| i.atomize()).collect::<XdmResult<_>>()?;
    let value = match atomized.as_slice() {
        [] => return Ok(Vec::new()),
        [v] => v.clone(),
        _ => return Err(XdmError::new("XPTY0004", "a constructor takes at most one item")),
    };
    let text = value.string_value();
    let bad = || XdmError::new("FORG0001", format!("cannot cast \"{text}\" to {}", item.name()));
    // a float casts to a number or a boolean as the double it widens to,
    // exactly
    let value = match (value, item) {
        (AtomicValue::Float(x), AsItem::Integer | AsItem::Decimal | AsItem::Boolean | AsItem::Double) => AtomicValue::Double(x as f64),
        (v, _) => v,
    };
    let out = match item {
        // a Gregorian fragment from itself, a date or dateTime (its fields,
        // its timezone), or a string by the fragment's lexical rules
        AsItem::G(k) => match value {
            AtomicValue::G(l, v) if l == k => AtomicValue::G(k, v),
            AtomicValue::Date(d) | AtomicValue::DateTime(d) => AtomicValue::G(k, crate::gregorian::from_date(&d, k)),
            AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) => match crate::gregorian::parse(&text, k) {
                Some(v) => AtomicValue::G(k, v),
                None if matches!(k, crate::gregorian::GKind::Year | crate::gregorian::GKind::YearMonth) && crate::gregorian::year_out_of_range(&text, k) => {
                    return Err(XdmError::new("FODT0001", format!("the year of \"{text}\" is beyond this kernel's range")))
                }
                None => return Err(bad()),
            },
            _ => return Err(XdmError::new("XPTY0004", format!("cannot cast {} to {}", value.type_name(), item.name()))),
        },
        // xs:anyURI from a string (its white space collapsed) or itself
        AsItem::AnyUri => match value {
            AtomicValue::AnyUri(s) => AtomicValue::AnyUri(s),
            AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) => AtomicValue::AnyUri(crate::value::collapse_whitespace(&text).into()),
            _ => return Err(XdmError::new("XPTY0004", format!("cannot cast {} to xs:anyURI", value.type_name()))),
        },
        // the binary types from strings by their lexical rules, from each
        // other by their octets (F&O 3.1 §19.1.6)
        AsItem::HexBinary | AsItem::Base64Binary => {
            let octets: Rc<[u8]> = match value {
                AtomicValue::HexBinary(b) | AtomicValue::Base64Binary(b) => b,
                AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) => {
                    let decoded = if item == AsItem::HexBinary { crate::value::hex_decode(&text) } else { crate::value::base64_decode(&text) };
                    decoded.ok_or_else(bad)?.into()
                }
                _ => return Err(XdmError::new("XPTY0004", format!("cannot cast {} to {}", value.type_name(), item.name()))),
            };
            if item == AsItem::HexBinary { AtomicValue::HexBinary(octets) } else { AtomicValue::Base64Binary(octets) }
        }
        // xs:float (F&O 3.1 §19.1.2.2): a number rounded to single
        // precision; a string by the double lexical rules, then rounded
        AsItem::Float => match value {
            AtomicValue::Float(x) => AtomicValue::Float(x),
            AtomicValue::Boolean(b) => AtomicValue::Float(if b { 1.0 } else { 0.0 }),
            ref v if is_numeric(v) => AtomicValue::Float(number(v) as f32),
            AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) => match double_lexical(&text) {
                Ok(x) => AtomicValue::Float(x as f32),
                Err(_) => return Err(bad()),
            },
            _ => return Err(bad()),
        },
        AsItem::AnyAtomic => value,
        // xs:untypedAtomic (F&O 3.1 §19.1.1): any atomic value's lexical form.
        AsItem::UntypedAtomic => AtomicValue::untyped(&text),
        AsItem::Str => AtomicValue::string(&text),
        // a type derived from xs:string (F&O 3.1 §19.3): any value's string
        // form, through the type's whiteSpace facet and lexical pattern —
        // xs:NMTOKEN(12.50) is "12.5", xs:NCName(12) FORG0001 (SaxonJ-HE
        // 13.0 and the engine, probe p47)
        AsItem::Derived(t) => match t.lexical(&text) {
            Some(v) => AtomicValue::String(v.into(), t),
            None => return Err(bad()),
        },
        // xs:boolean from a NUMERIC casts by value (F&O 3.1 casting to
        // xs:boolean): 0, -0 and NaN are false, every other number true —
        // xs:boolean(12) is true, not the lexical "12" refused
        // (select-1703). Only a string or untypedAtomic reads the lexical
        // space.
        AsItem::Boolean => match value {
            AtomicValue::Boolean(b) => AtomicValue::Boolean(b),
            AtomicValue::Integer(i) => AtomicValue::Boolean(!i.is_zero()),
            AtomicValue::Decimal(d) => AtomicValue::Boolean(!d.is_zero()),
            AtomicValue::Double(d) => AtomicValue::Boolean(!(d == 0.0 || d.is_nan())),
            _ => match text.trim() {
                "true" | "1" => AtomicValue::Boolean(true),
                "false" | "0" => AtomicValue::Boolean(false),
                _ => return Err(bad()),
            },
        },
        AsItem::Integer => match value {
            AtomicValue::Integer(i) => AtomicValue::Integer(i),
            // exactly the double's value, truncated, past 2^63 too (David,
            // 2026-10-28; QT4 xs-double-006/-007)
            AtomicValue::Double(d) if d.is_finite() => AtomicValue::Integer(Int::from_f64_trunc(d).expect("finite")),
            // NaN and the infinities have no integer (F&O 3.1 §19.1.2.3)
            AtomicValue::Double(_) => return Err(XdmError::new("FOCA0002", format!("cannot cast {text} to xs:integer"))),
            AtomicValue::Decimal(d) => AtomicValue::Integer(d.trunc()),
            AtomicValue::Boolean(b) => AtomicValue::Integer(Int::from(if b { 1 } else { 0 })),
            _ => match Int::parse(text.trim()) {
                Some(i) => AtomicValue::Integer(i),
                None => return Err(bad()),
            },
        },
        // xs:decimal (F&O 3.1 §19.1.2.2): an integer or decimal exactly, a
        // boolean 0 or 1, a finite double by its value, a string or
        // untypedAtomic by the decimal lexical space — no exponent.
        AsItem::Decimal => match value {
            AtomicValue::Decimal(d) => AtomicValue::Decimal(d),
            AtomicValue::Integer(i) => AtomicValue::Decimal(crate::value::Decimal::from_int(&i)),
            AtomicValue::Boolean(b) => AtomicValue::Decimal(crate::value::Decimal::from_integer(b as i64)),
            // the double's EXACT value, as the CL engine's
            // FLOAT-TO-EXACT-DECIMAL: xs:decimal(1 div 3e0) has 54
            // significant digits, and a map keyed by the double finds it
            // (same-key-008). A float arrives widened, exactly.
            AtomicValue::Double(d) if d.is_finite() => AtomicValue::Decimal(crate::value::Decimal::from_f64_exact(d).expect("finite")),
            AtomicValue::Double(_) => return Err(XdmError::new("FOCA0002", format!("cannot cast {text} to xs:decimal"))),
            _ => match crate::value::Decimal::parse(&text) {
                Some(v) => AtomicValue::Decimal(v),
                None => return Err(bad()),
            },
        },
        AsItem::Double if matches!(value, AtomicValue::Double(_)) => value,
        // a boolean casts to 1 or 0 (F&O 3.1 §19.1.2.2), not by its lexical form
        AsItem::Double if matches!(value, AtomicValue::Boolean(_)) => AtomicValue::Double(if value == AtomicValue::Boolean(true) { 1.0 } else { 0.0 }),
        // from a string by the double lexical rules — `Inf' and `inf' are
        // none, though Rust's parse admits them (K2-SeqExprCast-215..520)
        AsItem::Double => match value {
            AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) => AtomicValue::Double(double_lexical(&text).map_err(|_| bad())?),
            ref v => {
                let d = number(v);
                if d.is_nan() && !matches!(v, AtomicValue::Float(_)) {
                    return Err(bad());
                }
                AtomicValue::Double(d)
            }
        },
        // Between the three kinds (F&O 3.1 §19.3.1): a dateTime's date or
        // time part keeps its timezone; a date is a dateTime at midnight
        // (date-032 sorts by xs:date(.) over dateTimes and dates alike).
        AsItem::Date => match value {
            AtomicValue::Date(v) => AtomicValue::Date(v),
            AtomicValue::DateTime(v) => AtomicValue::Date(crate::value::DateTimeValue { hour: 0, minute: 0, second: 0, fraction: 0.0, ..v }),
            _ => match crate::value::parse_date_time(&text, true, false) {
                Some(v) => AtomicValue::Date(v),
                None if crate::value::year_out_of_range(&text, false) => return Err(XdmError::new("FODT0001", format!("the year of \"{text}\" is beyond this kernel's range"))),
                None => return Err(bad()),
            },
        },
        AsItem::Time => match value {
            AtomicValue::Time(v) => AtomicValue::Time(v),
            AtomicValue::DateTime(v) => AtomicValue::Time(crate::value::DateTimeValue { year: 1972, month: 12, day: 31, ..v }),
            _ => match crate::value::parse_date_time(&text, false, true) {
                Some(v) => AtomicValue::Time(v),
                None => return Err(bad()),
            },
        },
        AsItem::DateTime => match value {
            AtomicValue::DateTime(v) => AtomicValue::DateTime(v),
            AtomicValue::Date(v) => AtomicValue::DateTime(v),
            _ => match crate::value::parse_date_time(&text, true, true) {
                Some(v) => AtomicValue::DateTime(v),
                None if crate::value::year_out_of_range(&text, true) => return Err(XdmError::new("FODT0001", format!("the year of \"{text}\" is beyond this kernel's range"))),
                None => return Err(bad()),
            },
        },
        // Between the duration types, the other part dropped; from a string
        // by the target's lexical rules (F&O 3.1 §19.3.2).
        AsItem::Duration(k) => match value {
            AtomicValue::Duration(d) => AtomicValue::Duration(d.as_kind(k)),
            AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) => match crate::duration::DurationValue::parse(&text, k) {
                Some(d) => AtomicValue::Duration(d.checked()?),
                None => return Err(bad()),
            },
            _ => return Err(XdmError::new("XPTY0004", format!("cannot cast {} to {}", value.type_name(), item.name()))),
        },
        // A QName cannot be cast from a string at run time (the engine
        // answers FORG0001); the node kinds are not constructors at all.
        _ => return Err(bad()),
    };
    Ok(vec![Item::Atomic(out)])
}

/// One atomic value under the conversion rules: an untypedAtomic cast to
/// the expected type, a numeric promoted to it, anything else unchanged
/// (the type check that follows is what refuses a mismatch).
fn convert_atomic(a: AtomicValue, item: AsItem, _code: &str) -> AtomicValue {
    match (item, &a) {
        (AsItem::Str, AtomicValue::UntypedAtomic(u)) => AtomicValue::String(u.clone(), StrType::Str),
        // an untypedAtomic cast to a derived string by the type's facets; a
        // form the type does not admit stays untyped and is reported below
        (AsItem::Derived(t), AtomicValue::UntypedAtomic(u)) => match t.lexical(u) {
            Some(v) => AtomicValue::String(v.into(), t),
            None => a,
        },
        (AsItem::Integer, AtomicValue::UntypedAtomic(u)) => match Int::parse(u.trim()) {
            Some(i) => AtomicValue::Integer(i),
            None => a,
        },
        (AsItem::Double, AtomicValue::UntypedAtomic(u)) => {
            let d = parse_double(u);
            if d.is_nan() && u.trim() != "NaN" { a } else { AtomicValue::Double(d) }
        }
        (AsItem::Decimal, AtomicValue::UntypedAtomic(u)) => match crate::value::Decimal::parse(u) {
            Some(d) => AtomicValue::Decimal(d),
            None => a,
        },
        (AsItem::Boolean, AtomicValue::UntypedAtomic(u)) => match u.trim() {
            "true" | "1" => AtomicValue::Boolean(true),
            "false" | "0" => AtomicValue::Boolean(false),
            _ => a,
        },
        // An untypedAtomic cast to a date or time by its lexical rules; a
        // form the type does not admit stays untyped and the check that
        // follows reports it.
        (AsItem::Date, AtomicValue::UntypedAtomic(u)) => match crate::value::parse_date_time(u, true, false) {
            Some(v) => AtomicValue::Date(v),
            None => a,
        },
        (AsItem::Time, AtomicValue::UntypedAtomic(u)) => match crate::value::parse_date_time(u, false, true) {
            Some(v) => AtomicValue::Time(v),
            None => a,
        },
        (AsItem::DateTime, AtomicValue::UntypedAtomic(u)) => match crate::value::parse_date_time(u, true, true) {
            Some(v) => AtomicValue::DateTime(v),
            None => a,
        },
        // Numeric promotion (XPath 3.1 §3.1.5.2): integer and decimal to
        // double where a double is expected.
        (AsItem::Double, AtomicValue::Integer(_) | AtomicValue::Decimal(_)) => AtomicValue::Double(number(&a)),
        _ => a,
    }
}

/// A node KIND test in a pattern step (XPath 3.1 §2.5.5): the node's kind,
/// and for the named ones a name test over it. `element()` / `attribute()`
/// with no name admit any of that kind.
#[derive(Clone, Copy, Debug)]
pub enum KindTest {
    AnyNode,
    Text,
    Comment,
    /// `processing-instruction()` or `processing-instruction('target')`.
    Pi(Option<&'static str>),
    Element(Option<NameTest>),
    Attribute(Option<NameTest>),
    DocumentNode,
}

/// What a pattern step tests: a name (`a`, `*`, `p:*`, `*:a`) or a kind.
#[derive(Clone, Copy, Debug)]
pub enum StepTest {
    Name(NameTest),
    Kind(KindTest),
}

/// The axis a pattern step is on. A pattern step is child, attribute or —
/// for a leading `document-node()` — self (XSLT 3.0 §5.5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepAxis {
    Child,
    Attribute,
    SelfAxis,
}

impl KindTest {
    pub fn matches(&self, node: NodeRef<'_>) -> bool {
        match (self, node.kind()) {
            (KindTest::AnyNode, _) => true,
            (KindTest::Text, NodeKind::Text) => true,
            (KindTest::Comment, NodeKind::Comment) => true,
            (KindTest::Pi(None), NodeKind::ProcessingInstruction) => true,
            (KindTest::Pi(Some(t)), NodeKind::ProcessingInstruction) => {
                node.name().map(|n| n.local.as_ref() == *t).unwrap_or(false)
            }
            (KindTest::Element(None), NodeKind::Element) => true,
            (KindTest::Element(Some(t)), NodeKind::Element) => t.matches(node.name()),
            (KindTest::Attribute(None), NodeKind::Attribute) => true,
            (KindTest::Attribute(Some(t)), NodeKind::Attribute) => t.matches(node.name()),
            (KindTest::DocumentNode, NodeKind::Document) => true,
            _ => false,
        }
    }
}

impl StepTest {
    fn matches(&self, node: NodeRef<'_>) -> bool {
        match self {
            // The NAME only; the principal node kind is `matches_step`'s.
            StepTest::Name(t) => t.matches(node.name()),
            StepTest::Kind(k) => k.matches(node),
        }
    }
}

/// Does NODE match a pattern step's AXIS and TEST? The axis says where the
/// node must sit — a child step's node has a parent and is not an
/// attribute, an attribute step's node IS one — and the test judges it.
pub fn matches_step(node: NodeRef<'_>, axis: StepAxis, test: StepTest) -> bool {
    let placed = match axis {
        // XSLT 3.0 §5.5.3's CHILD-OR-TOP axis: a child step also matches a
        // PARENTLESS element, comment, processing instruction or text node
        // (`match="text()"` fires for the text node an `as="text()"`
        // variable holds — match-106/112–118). Until 2026-09-19 the child
        // step required a parent, the 2.0 rule.
        StepAxis::Child => match node.parent() {
            Some(_) => node.kind() != NodeKind::Attribute,
            None => matches!(
                node.kind(),
                NodeKind::Element | NodeKind::Comment | NodeKind::ProcessingInstruction | NodeKind::Text
            ),
        },
        StepAxis::Attribute => node.kind() == NodeKind::Attribute,
        StepAxis::SelfAxis => true,
    };
    // A NAME test matches only the axis's PRINCIPAL node kind (XPath 3.1
    // §3.3.2.1): attributes on the attribute axis, elements otherwise. A
    // processing instruction has a name — its target — and `*` matched it
    // until 2026-09-19 (number-4701: `from="/*"` reset at a top-level PI).
    let principal = match (test, axis) {
        (StepTest::Name(_), StepAxis::Attribute) => node.kind() == NodeKind::Attribute,
        (StepTest::Name(_), _) => node.kind() == NodeKind::Element,
        (StepTest::Kind(_), _) => true,
    };
    placed && principal && test.matches(node)
}

/// A pattern step's PREDICATES over NODE (XSLT 3.0 §5.5.3, the engine's
/// PREDICATES-MATCH-P): the step's sibling sequence is filtered by each
/// predicate in turn, and each filter RENUMBERS the survivors — so in
/// `foo[@att1='c'][2]` the `[2]` counts among the foos that passed the
/// first predicate, not among all foos (match-021). NODE matches when it
/// survives them all.
pub fn pattern_predicates_match<'d>(
    node: NodeRef<'d>,
    axis: StepAxis,
    test: StepTest,
    preds: &[&dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>>],
) -> XdmResult<bool> {
    let mut seq: Vec<NodeRef<'d>> = match node.parent() {
        Some(parent) => {
            let candidates: Vec<NodeRef<'d>> = if axis == StepAxis::Attribute {
                parent.attributes().collect()
            } else {
                parent.children().collect()
            };
            candidates.into_iter().filter(|c| matches_step(*c, axis, test)).collect()
        }
        // A parentless node is its own only sibling.
        None => vec![node],
    };
    for pred in preds {
        let size = seq.len();
        let mut kept = Vec::new();
        for (i, n) in seq.iter().enumerate() {
            let focus = Focus { item: Some(Item::Node(*n)), position: i + 1, size };
            if pattern_predicate_holds(pred(&focus).and_then(|v| predicate_holds(&v, &focus)))? {
                kept.push(*n);
            }
        }
        seq = kept;
    }
    Ok(seq.iter().any(|n| n.is_same(&node)))
}

/// The predicate pattern `.[p]` (XSLT 3.0 §5.5.2): an item matches when
/// every predicate holds with THAT ITEM as the context item, at position
/// and size 1 — not, as `pattern_predicates_match` does, its position
/// among the siblings a step selected. The engine's PATTERN-CONTEXT-ITEM
/// method draws the same distinction, and for the same reason: `.`
/// matches any item, and an atomic value has no siblings to be numbered
/// among.
pub fn context_item_predicates_match<'d>(
    item: &Item<'d>,
    preds: &[&dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>>],
) -> XdmResult<bool> {
    let focus = Focus { item: Some(item.clone()), position: 1, size: 1 };
    for pred in preds {
        if !pattern_predicate_holds(pred(&focus).and_then(|v| predicate_holds(&v, &focus)))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// XSLT 3.0 §5.5.4: "A dynamic error or type error that occurs during the
/// evaluation of a pattern against a particular item has the effect that
/// the item being tested is treated as not matching the pattern" — so a
/// predicate that raises is false for that candidate. The engine's
/// EVAL-PREDICATE-ON-NODE keeps one exception, the circularity the spec
/// says overrides the rule (XTDE0640), and so does this. import-1201's
/// `*[.=117]` casts the document element's whole text to xs:double:
/// FORG0001, no match, not a failed transformation.
fn pattern_predicate_holds(r: XdmResult<bool>) -> XdmResult<bool> {
    match r {
        Err(e) if e.code == "XTDE0640" => Err(e),
        Err(_) => Ok(false),
        ok => ok,
    }
}

/// One step of a path pattern, outermost first: a step's own test and
/// predicates as a closure over a candidate node, or the `//` CONNECTOR,
/// which consumes no node.
pub enum PatternStep<'s, 'd> {
    Connector,
    Step(&'s dyn Fn(NodeRef<'d>) -> XdmResult<bool>),
}

/// Does NODE match the path pattern STEPS (XSLT 3.0 §5.5.3), walked as
/// the engine walks it (patterns.lisp MATCH-PATTERN-ON-NODE): the
/// innermost step tests NODE itself; each outer step tests the PARENT of
/// the node the walk stands on; a connector lets the rest of the walk
/// restart at ANY ancestor-or-self, BACKTRACKING across choices (`a/b//c`
/// must try the farther b when the nearer one's parent is not an a); an
/// ABSOLUTE pattern's first step must be a child of the document node.
pub fn matches_path<'d>(node: NodeRef<'d>, steps: &[PatternStep<'_, 'd>], absolute: bool) -> XdmResult<bool> {
    match steps.split_last() {
        None => Ok(absolute && node.kind() == NodeKind::Document),
        Some((PatternStep::Step(inner), outer)) => {
            if !inner(node)? {
                return Ok(false);
            }
            walk_pattern(node, outer, absolute)
        }
        Some((PatternStep::Connector, _)) => Ok(false),
    }
}

fn walk_pattern<'d>(current: NodeRef<'d>, outer: &[PatternStep<'_, 'd>], absolute: bool) -> XdmResult<bool> {
    match outer.split_last() {
        None => Ok(!absolute || current.parent().map(|p| p.kind() == NodeKind::Document).unwrap_or(false)),
        Some((PatternStep::Connector, rest)) => {
            let mut n = Some(current);
            while let Some(c) = n {
                if walk_pattern(c, rest, absolute)? {
                    return Ok(true);
                }
                n = c.parent();
            }
            Ok(false)
        }
        Some((PatternStep::Step(step), rest)) => match current.parent() {
            Some(p) if step(p)? => walk_pattern(p, rest, absolute),
            _ => Ok(false),
        },
    }
}

/// Does NODE pass an outer pattern step's name test — an element with
/// that name (its place is already fixed by the walk)?
pub fn matches_element(node: NodeRef<'_>, test: NameTest) -> bool {
    node.kind() == NodeKind::Element && test.matches(node.name())
}

/// An OUTER pattern step's judgment: the walk has fixed the node's place,
/// so only the test is left.
pub fn matches_outer(node: NodeRef<'_>, test: StepTest) -> bool {
    match test {
        StepTest::Name(t) => matches_element(node, t),
        StepTest::Kind(k) => k.matches(node),
    }
}

/// Does NODE match the step `child::TEST` — an element with that name
/// that has a parent?
pub fn matches_child_element(node: NodeRef<'_>, test: NameTest) -> bool {
    node.kind() == NodeKind::Element && test.matches(node.name()) && node.parent().is_some()
}

// ---- xsl:sort (XSLT 3.0 §13) -------------------------------------------

/// `data-type` on xsl:sort: absent compares by the values' own types; text
/// and number are the XSLT 1.0 conversions (`fn:string` / `fn:number`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDataType {
    ByType,
    Text,
    Number,
}

/// One xsl:sort: its key over a focus, its order, its data-type, and
/// whether a key of several items takes its first (XSLT 1.0 behavior) or
/// is XTTE1020.
pub struct SortKey<'a, 'd> {
    pub key: &'a dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>>,
    pub descending: bool,
    pub data_type: SortDataType,
    pub first_item: bool,
}

/// A sort key's value: EMPTY, or one atomic value (a node's string value
/// as xs:string, the engine's EVAL-SORT-KEY / SORT-KEY-COMPARE-BY-TYPE).
fn sort_key_value(seq: Seq<'_>, first_item: bool, data_type: SortDataType) -> XdmResult<Option<AtomicValue>> {
    let one = match seq.len() {
        0 => None,
        1 => Some(seq.into_iter().next().expect("one")),
        n if first_item => {
            let _ = n;
            Some(seq.into_iter().next().expect("first"))
        }
        n => {
            return Err(XdmError::new(
                "XTTE1020",
                format!("xsl:sort: the sort key value is a sequence of {n} items, not one"),
            ))
        }
    };
    let atom = match one {
        None => None,
        Some(Item::Node(n)) => Some(AtomicValue::String(n.string_value().into(), StrType::Str)),
        Some(Item::Atomic(AtomicValue::UntypedAtomic(s))) => Some(AtomicValue::String(s, StrType::Str)),
        Some(Item::Atomic(a)) => Some(a),
        Some(Item::Function(_) | Item::Map(_) | Item::Array(_)) => return Err(XdmError::new("FOTY0013", "xsl:sort: a function item cannot be a sort key")),
    };
    // XSLT 3.0 §13.1.2: data-type converts EVERY key, the empty one included —
    // fn:number(()) is NaN and fn:string(()) is "", both ordinary values.
    Ok(match data_type {
        SortDataType::ByType => atom,
        SortDataType::Number => Some(AtomicValue::Double(atom.as_ref().map(number).unwrap_or(f64::NAN))),
        SortDataType::Text => Some(AtomicValue::String(atom.map(|a| a.string_value()).unwrap_or_default().into(), StrType::Str)),
    })
}

/// XSLT 3.0 §13.1.2: the empty key precedes every other; NaN values are equal to
/// each other and precede every other number; any other pair is ordered by
/// the XPath `lt` operator, whose refusal is XTDE1030.
fn sort_key_compare(a: &Option<AtomicValue>, b: &Option<AtomicValue>) -> XdmResult<std::cmp::Ordering> {
    use std::cmp::Ordering::*;
    let (x, y) = match (a, b) {
        (None, None) => return Ok(Equal),
        (None, Some(_)) => return Ok(Less),
        (Some(_), None) => return Ok(Greater),
        (Some(x), Some(y)) => (x, y),
    };
    let nan = |v: &AtomicValue| matches!(v, AtomicValue::Double(d) if d.is_nan());
    match (nan(x), nan(y)) {
        (true, true) => return Ok(Equal),
        (true, false) if is_numeric(y) => return Ok(Less),
        (false, true) if is_numeric(x) => return Ok(Greater),
        _ => {}
    }
    let lt = |p: &AtomicValue, q: &AtomicValue| -> XdmResult<bool> {
        compare_atomic(p, q, Cmp::Lt).map_err(|_| {
            XdmError::new(
                "XTDE1030",
                format!("sort keys of types {} and {} cannot be ordered", p.type_name(), q.type_name()),
            )
        })
    };
    Ok(if lt(x, y)? {
        Less
    } else if lt(y, x)? {
        Greater
    } else {
        Equal
    })
}

/// `xsl:sort` over SEQ: each item's keys computed with the item as the
/// focus (its position in SEQ, SEQ's size), then a STABLE sort — ties keep
/// SEQ's order.
pub fn sort_items<'d>(seq: Seq<'d>, keys: &[SortKey<'_, 'd>]) -> XdmResult<Seq<'d>> {
    let size = seq.len();
    let mut keyed: Vec<(Item<'d>, Vec<Option<AtomicValue>>)> = Vec::with_capacity(size);
    for (i, item) in seq.into_iter().enumerate() {
        let focus = Focus { item: Some(item.clone()), position: i + 1, size };
        let mut values = Vec::with_capacity(keys.len());
        for k in keys {
            values.push(sort_key_value((k.key)(&focus)?, k.first_item, k.data_type)?);
        }
        keyed.push((item, values));
    }
    let mut failure: Option<XdmError> = None;
    keyed.sort_by(|(_, a), (_, b)| {
        for (i, k) in keys.iter().enumerate() {
            match sort_key_compare(&a[i], &b[i]) {
                Ok(std::cmp::Ordering::Equal) => continue,
                Ok(o) => return if k.descending { o.reverse() } else { o },
                Err(e) => {
                    failure.get_or_insert(e);
                    return std::cmp::Ordering::Equal;
                }
            }
        }
        std::cmp::Ordering::Equal
    });
    match failure {
        Some(e) => Err(e),
        None => Ok(keyed.into_iter().map(|(item, _)| item).collect()),
    }
}

// ---- xsl:key and fn:key (XSLT 3.0 §20.2) -------------------------------

/// One xsl:key declaration: its match pattern and its use expression.
pub struct KeyDef<'a, 'd> {
    pub matches: &'a dyn Fn(NodeRef<'d>) -> XdmResult<bool>,
    pub use_expr: &'a dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>>,
}

/// A key value as the engine compares it (STRINGIFY-KEY-VALUE): an
/// untyped value or a node's is its string; numbers by value.
fn key_atom(item: &Item<'_>) -> XdmResult<AtomicValue> {
    Ok(match item.atomize()? {
        AtomicValue::UntypedAtomic(s) => AtomicValue::String(s, StrType::Str),
        a => a,
    })
}

fn key_values_equal(a: &AtomicValue, b: &AtomicValue) -> bool {
    if is_numeric(a) || is_numeric(b) {
        return is_numeric(a) && is_numeric(b) && number(a) == number(b);
    }
    compare_atomic(a, b, Cmp::Eq).unwrap_or(false)
}

fn tree_root<'d>(node: NodeRef<'d>) -> NodeRef<'d> {
    let mut n = node;
    while let Some(p) = n.parent() {
        n = p;
    }
    n
}

/// `fn:key` naming a key no xsl:key declares: XTDE1260 when the call is
/// EVALUATED (the engine's BUILD-KEY-INDEX), not when the stylesheet is
/// compiled — an uncalled key() in a module is no error.
pub fn no_such_key<'d>(name: &str) -> XdmResult<Seq<'d>> {
    Err(XdmError::new("XTDE1260", format!("no xsl:key declaration named {name} is in scope")))
}

thread_local! {
    /// The keys whose index is being BUILT right now, as (name, document).
    /// A re-entry for a pair already here means the key's match or use
    /// expression calls key() on a key that calls back — XSLT 3.0 §20.2,
    /// XTDE0640, a non-recoverable dynamic error. The engine keeps the
    /// same set under the same rule (*KEYS-IN-FLIGHT*, src/fn/context.lisp);
    /// without it the recursion is infinite, and here — where nothing
    /// limits the stack — it is an ABORT rather than an error, which the
    /// ratchet could only book as ERR-SAME (error-0640g, 2026-09-22).
    static KEYS_IN_FLIGHT: std::cell::RefCell<Vec<(String, usize)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Pops the in-flight entry however the lookup leaves — an error path
/// included, since a key that raises must not stay marked in-flight for
/// the rest of the transformation.
struct KeyInFlight;

impl Drop for KeyInFlight {
    fn drop(&mut self) {
        KEYS_IN_FLIGHT.with(|k| {
            k.borrow_mut().pop();
        });
    }
}

/// Mark (NAME, the document of ROOT) as being built, or answer XTDE0640
/// when it already is. The guard returned pops the mark when it drops.
fn enter_key<'d>(name: &str, root: NodeRef<'d>) -> XdmResult<KeyInFlight> {
    let doc = root.document() as *const Document as usize;
    let circular = KEYS_IN_FLIGHT.with(|k| {
        let mut keys = k.borrow_mut();
        if keys.iter().any(|(n, d)| n == name && *d == doc) {
            true
        } else {
            keys.push((name.to_string(), doc));
            false
        }
    });
    if circular {
        return Err(XdmError::new(
            "XTDE0640",
            format!("circular key definition — key {name} references key() directly or indirectly in its match or use expression"),
        ));
    }
    Ok(KeyInFlight)
}

/// `fn:key(name, values[, top])`: the nodes of the SELECTED SUBTREE that
/// some declaration of the key matches and whose key value equals one of
/// VALUES — distinct, in document order (XSLT 3.0 §20.2.2). Without TOP the
/// subtree is the context node's document (XTDE1270 when that tree's root
/// is not a document node); with it, the nodes that have TOP as an
/// ancestor-or-self. Every node is visited per call: no index.
pub fn key_lookup<'d>(name: &str, focus: &Focus<'d>, defs: &[KeyDef<'_, 'd>], values: &[Item<'d>], top: Option<&[Item<'d>]>) -> XdmResult<Seq<'d>> {
    // XSLT 3.0 §20.2.2, XTDE1270: no context node (absent, as inside
    // xsl:function — error-1270a — or not a node), or a tree searched that
    // is not rooted at a document node, whether it is $top's or the
    // context node's.
    let anchor_root = match top {
        Some([Item::Node(n)]) => tree_root(*n),
        Some(_) => return Err(XdmError::new("XPTY0004", "fn:key: $top is not a single node")),
        None => match &focus.item {
            Some(Item::Node(n)) => tree_root(*n),
            _ => return Err(XdmError::new("XTDE1270", "fn:key: there is no context node")),
        },
    };
    if anchor_root.kind() != NodeKind::Document {
        return Err(XdmError::new("XTDE1270", "fn:key: the tree searched is not rooted at a document node"));
    }
    let root = match top {
        Some([Item::Node(n)]) => *n,
        _ => anchor_root,
    };
    // From here the key's own match and use expressions run, so this is
    // where the key is "being built" for circularity's purposes.
    let _in_flight = enter_key(name, anchor_root)?;
    let wanted: Vec<AtomicValue> = values.iter().map(key_atom).collect::<XdmResult<_>>()?;
    let mut candidates = vec![root];
    if root.kind() == NodeKind::Element {
        candidates.extend(root.attributes());
    }
    for n in root.descendants() {
        candidates.push(n);
        if n.kind() == NodeKind::Element {
            candidates.extend(n.attributes());
        }
    }
    let mut out: Seq<'d> = Vec::new();
    for node in candidates {
        let mut hit = false;
        for def in defs {
            if !(def.matches)(node)? {
                continue;
            }
            let used = (def.use_expr)(&Focus::of_node(node))?;
            let used: Vec<AtomicValue> = used.iter().map(key_atom).collect::<XdmResult<_>>()?;
            if used.iter().any(|u| wanted.iter().any(|w| key_values_equal(u, w))) {
                hit = true;
                break;
            }
        }
        if hit {
            out.push(Item::Node(node));
        }
    }
    Ok(in_document_order(out))
}

// ---- xsl:number (XSLT 3.0 §12) -----------------------------------------

/// A place marker: a non-negative integer, or — XSLT 1.0 behavior only —
/// a value that is not one, formatted as the string `NaN`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Marker {
    N(u64),
    /// An integer beyond u64 — `value="1e100"` is exact under
    /// xs:integer(round(.)).
    Big(Int),
    /// A number re-based below zero by start-at (XSLT 3.0 §12.1), printed as a
    /// signed decimal whatever the token (SaxonJ-HE 13.0).
    Neg(i64),
    NaN,
}

/// xsl:number's XSLT 3.0 §12.1 / §12.4 options once evaluated and checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NumberOptions {
    /// (separator, size): only when BOTH attributes are present, the
    /// size positive and the separator non-empty.
    pub grouping: Option<(String, usize)>,
    pub ordinal: bool,
    pub start_at: Vec<i64>,
    /// The lang numbers in words are asked for in, where it is given.
    pub lang: Option<String>,
    /// What an ordinal attribute says beside yes: an ending (-er) or the name
    /// of a set of rules (%spellout-ordinal-feminine), in LANG.
    pub ordinal_detail: String,
}

/// Evaluate-then-check xsl:number's options as the engine's
/// XSL-NUMBER-OPTIONS does, in its order: grouping-size, lang,
/// letter-value, start-at — each invalid value XTDE0030.
pub fn number_options(
    separator: Option<&str>,
    size: Option<&str>,
    ordinal: Option<&str>,
    lang: Option<&str>,
    letter_value: Option<&str>,
    start_at: Option<&str>,
) -> XdmResult<NumberOptions> {
    let bad = |what: &str, v: &str| XdmError::new("XTDE0030", format!("xsl:number: {what}=\"{v}\" is not a valid value"));
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let size_n = match size {
        None => None,
        Some(v) => {
            let t = v.trim_matches(|c: char| c.is_whitespace());
            let body = t.strip_prefix(['+', '-']).unwrap_or(t);
            if !digits(body) {
                return Err(bad("grouping-size", v));
            }
            t.parse::<i64>().ok()
        }
    };
    if let Some(v) = lang {
        let ok = v.is_empty()
            || v.split('-').enumerate().all(|(i, part)| {
                (1..=8).contains(&part.len())
                    && part.bytes().all(|b| if i == 0 { b.is_ascii_alphabetic() } else { b.is_ascii_alphanumeric() })
            });
        if !ok {
            return Err(bad("lang", v));
        }
    }
    if let Some(v) = letter_value {
        if v != "alphabetic" && v != "traditional" {
            return Err(bad("letter-value", v));
        }
    }
    let start = match start_at {
        None => Vec::new(),
        Some(v) => {
            let edge = |c: Option<char>| c.map(|c| c.is_whitespace()).unwrap_or(true);
            let parts: Vec<&str> = v.split_whitespace().collect();
            let ok = !edge(v.chars().next())
                && !edge(v.chars().last())
                && parts.iter().all(|p| digits(p.strip_prefix('-').unwrap_or(p)));
            if !ok {
                return Err(bad("start-at", v));
            }
            parts.iter().map(|p| p.parse::<i64>().unwrap_or(0)).collect()
        }
    };
    Ok(NumberOptions {
        grouping: match (separator, size_n) {
            (Some(sep), Some(n)) if n > 0 && !sep.is_empty() => Some((sep.to_string(), n as usize)),
            _ => None,
        },
        ordinal: match ordinal {
            None => false,
            Some(v) => !matches!(v.trim_matches(' '), "" | "no" | "0" | "false"),
        },
        start_at: start,
        lang: lang.filter(|l| !l.is_empty()).map(str::to_string),
        ordinal_detail: ordinal.map(|v| v.trim_matches(' ')).filter(|v| v.starts_with(['-', '%'])).unwrap_or_default().to_string(),
    })
}

/// XSLT 3.0 §12.1: the Ith marker re-based by the Ith start-at integer (the last
/// one past the end): `$V[$i] + $S[$i] - 1`.
pub fn number_rebase(markers: Vec<Marker>, start_at: &[i64]) -> Vec<Marker> {
    if start_at.is_empty() {
        return markers;
    }
    markers
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let s = start_at.get(i).or(start_at.last()).copied().unwrap_or(1);
            match m {
                Marker::N(n) => {
                    let v = n as i128 + s as i128 - 1;
                    if v >= 0 { marker(Int::from_i128(v)) } else { Marker::Neg(v as i64) }
                }
                Marker::Big(n) => marker(n.add(&Int::from(s - 1))),
                other => other,
            }
        })
        .collect()
}

/// N, not negative, as the marker that holds it.
fn marker(n: Int) -> Marker {
    match n.to_i128().and_then(|v| u64::try_from(v).ok()) {
        Some(v) => Marker::N(v),
        None => Marker::Big(n),
    }
}

/// XSLT 3.0 §12.2: `xsl:number/@value` — atomized, each item through
/// `xs:integer(round(number(.)))`, XTDE0980 for one that is not a
/// non-negative integer. With XSLT 1.0 behavior (COMPAT) only the first
/// item counts, an empty value is NaN, and NaN is formatted rather than
/// raised.
pub fn number_value_markers(seq: &[Item<'_>], compat: bool) -> XdmResult<Vec<Marker>> {
    let atoms: Vec<AtomicValue> = seq.iter().map(|i| i.atomize()).collect::<XdmResult<_>>()?;
    let atoms: Vec<Option<AtomicValue>> = if compat {
        vec![atoms.into_iter().next()]
    } else {
        atoms.into_iter().map(Some).collect()
    };
    let mut out = Vec::new();
    for a in atoms {
        // an integer as it is (a double holds 53 bits of one), another number rounded
        let exact = match &a {
            Some(AtomicValue::Integer(i)) if !compat => Some(i.clone()),
            _ => None,
        };
        let d = if exact.is_some() { 0.0 } else { a.as_ref().map(number).unwrap_or(f64::NAN) };
        let n = exact.or_else(|| Some((d + 0.5).floor()).filter(|r| r.is_finite()).and_then(Int::from_f64_trunc)).filter(|n| !n.is_negative());
        if let Some(n) = n {
            out.push(marker(n));
        } else if compat {
            out.push(Marker::NaN);
        } else {
            return Err(XdmError::new(
                "XTDE0980",
                format!("xsl:number: the value {} is not a non-negative integer", a.as_ref().map(AtomicValue::string_value).unwrap_or_default()),
            ));
        }
    }
    Ok(out)
}

/// The default count pattern (XSLT 3.0 §12.3): a node of NODE's kind and, where the
/// kind has a name, NODE's expanded name.
pub fn same_kind_and_name(node: NodeRef<'_>, like: NodeRef<'_>) -> bool {
    if node.kind() != like.kind() {
        return false;
    }
    match (node.name(), like.name()) {
        (Some(a), Some(b)) => a.same_expanded(b),
        (None, None) => true,
        _ => false,
    }
}

pub type NodeTest<'a, 'd> = &'a dyn Fn(NodeRef<'d>) -> XdmResult<bool>;

/// `matches-from`: the from pattern, or the root of a tree (XSLT 3.0 §12.3).
fn matches_from<'d>(node: NodeRef<'d>, from: Option<NodeTest<'_, 'd>>) -> XdmResult<bool> {
    Ok(node.parent().is_none() || matches!(from, Some(f) if f(node)?))
}

fn ancestors_or_self<'d>(node: NodeRef<'d>) -> Vec<NodeRef<'d>> {
    let mut out = vec![node];
    let mut n = node;
    while let Some(p) = n.parent() {
        out.push(p);
        n = p;
    }
    out // innermost first
}

fn sibling_number<'d>(node: NodeRef<'d>, count: NodeTest<'_, 'd>) -> XdmResult<u64> {
    let mut k = 1;
    if let Some(parent) = node.parent() {
        if node.kind() != NodeKind::Attribute {
            for s in parent.children() {
                if s.is_same(&node) {
                    break;
                }
                if count(s)? {
                    k += 1;
                }
            }
        }
    }
    Ok(k)
}

/// XSLT 3.0 §12.3 level="single": the innermost ancestor-or-self that matches COUNT,
/// if it lies within the innermost ancestor-or-self that matches FROM (or
/// the root), numbered by its preceding siblings that match COUNT.
pub fn number_single<'d>(node: NodeRef<'d>, count: NodeTest<'_, 'd>, from: Option<NodeTest<'_, 'd>>) -> XdmResult<Vec<Marker>> {
    let chain = ancestors_or_self(node);
    let mut a = None;
    for n in &chain {
        if count(*n)? {
            a = Some(*n);
            break;
        }
    }
    let mut f = None;
    for n in &chain {
        if matches_from(*n, from)? {
            f = Some(*n);
            break;
        }
    }
    match (a, f) {
        (Some(a), Some(f)) if ancestors_or_self(a).iter().any(|x| x.is_same(&f)) => Ok(vec![Marker::N(sibling_number(a, count)?)]),
        _ => Ok(Vec::new()),
    }
}

/// XSLT 3.0 §12.3 level="multiple": every ancestor-or-self that matches COUNT within
/// the innermost FROM (or root), outermost first, each numbered as single.
pub fn number_multiple<'d>(node: NodeRef<'d>, count: NodeTest<'_, 'd>, from: Option<NodeTest<'_, 'd>>) -> XdmResult<Vec<Marker>> {
    let chain = ancestors_or_self(node);
    let mut f = None;
    for n in &chain {
        if matches_from(*n, from)? {
            f = Some(*n);
            break;
        }
    }
    let mut out = Vec::new();
    for n in chain.iter().rev() {
        if !count(*n)? {
            continue;
        }
        if let Some(f) = f {
            if ancestors_or_self(*n).iter().any(|x| x.is_same(&f)) {
                out.push(Marker::N(sibling_number(*n, count)?));
            }
        }
    }
    Ok(out)
}

/// XSLT 3.0 §12.3 level="any": the nodes that precede NODE or are its ancestors-or-
/// self (attributes and namespaces are not preceding), matching COUNT, from
/// the last such node that matches FROM (or the root) on, counted; empty
/// when none.
pub fn number_any<'d>(node: NodeRef<'d>, count: NodeTest<'_, 'd>, from: Option<NodeTest<'_, 'd>>) -> XdmResult<Vec<Marker>> {
    let root = tree_root(node);
    // (preceding | ancestor-or-self) in document order: every non-attribute
    // node strictly before NODE (its ancestors among them), then NODE.
    let mut candidates = Vec::new();
    if !node.is_same(&root) {
        candidates.push(root);
        candidates.extend(root.descendants().into_iter().filter(|n| n.order_key() < node.order_key()));
    }
    candidates.push(node);
    let mut total = 0u64;
    for n in candidates {
        // FROM resets the count, and the FROM node itself is counted when it
        // matches COUNT: $AF is `$A[. is $F or . >> $F]`.
        if matches_from(n, from)? {
            total = 0;
        }
        if count(n)? {
            total += 1;
        }
    }
    Ok(if total > 0 { vec![Marker::N(total)] } else { Vec::new() })
}

fn alphabetic(mut n: u64) -> String {
    if n < 1 {
        return n.to_string();
    }
    let mut chars = Vec::new();
    while n > 0 {
        n -= 1;
        chars.push((b'a' + (n % 26) as u8) as char);
        n /= 26;
    }
    chars.iter().rev().collect()
}

fn roman(n: u64) -> String {
    if !(1..=3999).contains(&n) {
        return n.to_string();
    }
    let table = [
        (1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"),
        (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i"),
    ];
    let mut out = String::new();
    let mut rest = n;
    for (v, s) in table {
        while rest >= v {
            out.push_str(s);
            rest -= v;
        }
    }
    out
}

const UNITS: [&str; 20] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
    "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
];
const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
const ORDINAL_UNITS: [&str; 20] = [
    "zeroth", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
    "tenth", "eleventh", "twelfth", "thirteenth", "fourteenth", "fifteenth", "sixteenth",
    "seventeenth", "eighteenth", "nineteenth",
];

/// English number words — the engine's %INT-WORDS (fn/format-integer.lisp),
/// itself SaxonJ-HE 13.0's shape: a scale is followed by " and " when what
/// remains is under a hundred and by a space otherwise (1001 "one thousand
/// and one", 1100 "one thousand one hundred"); an ordinal ending falls on
/// the last word ("one millionth", "twenty-first").
pub fn number_words(n: u64, ordinal: bool) -> String {
    fn scale(n: u64, unit: u64, name: &str, ord: bool) -> String {
        let (q, r) = (n / unit, n % unit);
        let head = format!("{} {}", words(q, false), name);
        if r == 0 {
            if ord { format!("{head}th") } else { head }
        } else {
            format!("{head}{}{}", if r < 100 { " and " } else { " " }, words(r, ord))
        }
    }
    fn words(n: u64, ord: bool) -> String {
        if n < 20 {
            (if ord { ORDINAL_UNITS[n as usize] } else { UNITS[n as usize] }).to_string()
        } else if n < 100 {
            let tens = TENS[(n / 10) as usize];
            if n % 10 == 0 {
                if ord { format!("{}ieth", &tens[..tens.len() - 1]) } else { tens.to_string() }
            } else {
                format!("{tens}-{}", words(n % 10, ord))
            }
        } else if n < 1_000 {
            scale(n, 100, "hundred", ord)
        } else if n < 1_000_000 {
            scale(n, 1_000, "thousand", ord)
        } else if n < 1_000_000_000 {
            scale(n, 1_000_000, "million", ord)
        } else {
            scale(n, 1_000_000_000, "billion", ord)
        }
    }
    words(n, ordinal)
}

/// N in words cased by the token: `w` lower, `W` upper, `Ww` title — each
/// word and hyphenated part capitalised except the joining "and" (the
/// engine's INT-WORDS-CASED; Saxon "One Hundred and One").
fn cased_words(n: u64, token: &str, ordinal: bool) -> String {
    let words = number_words(n, ordinal);
    match token {
        "w" => words,
        "W" => words.to_uppercase(),
        _ => {
            let mut out = String::new();
            let mut start = true;
            let mut word = String::new();
            let flush = |word: &mut String, out: &mut String| {
                if word != "and" {
                    let mut cs = word.chars();
                    if let Some(c) = cs.next() {
                        out.extend(c.to_uppercase());
                        out.push_str(cs.as_str());
                    }
                } else {
                    out.push_str(word);
                }
                word.clear();
            };
            for c in words.chars() {
                if c == ' ' || c == '-' {
                    flush(&mut word, &mut out);
                    out.push(c);
                    start = true;
                } else {
                    word.push(c);
                    start = false;
                }
            }
            let _ = start;
            flush(&mut word, &mut out);
            out
        }
    }
}

fn ordinal_suffix(n: u64) -> &'static str {
    match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    }
}

/// DIGITS with SEPARATOR between every SIZE of them from the right.
fn group_digits(digits: &str, separator: &str, size: usize) -> String {
    let mut out = String::new();
    let len = digits.chars().count();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (len - i) % size == 0 {
            out.push_str(separator);
        }
        out.push(c);
    }
    out
}

/// One format token (XSLT 3.0 §12.4): `a', `A', `i', `I', `w', `W', `Ww', a
/// sequence the table has ([`crate::numbering`]), or else decimal digits.
/// Alphabetic and roman tokens have no ordinal form. Words are in OPTS' lang
/// where CLDR has rules for it, else in English, which the section leaves to
/// the implementation.
fn format_token(n: u64, token: &str, opts: &NumberOptions) -> String {
    match token {
        "a" => alphabetic(n),
        "A" => alphabetic(n).to_uppercase(),
        "i" => roman(n),
        "I" => roman(n).to_uppercase(),
        "w" | "W" | "Ww" => {
            let ordinal = opts.ordinal.then_some(opts.ordinal_detail.as_str());
            match opts.lang.as_deref().and_then(|l| crate::rbnf::words_in_language(n.into(), token, l, ordinal, None)) {
                Some(Ok(words)) => words,
                _ => cased_words(n, token, opts.ordinal),
            }
        }
        _ => {
            let mut chars = token.chars();
            if let (Some(c), None) = (chars.next(), chars.next()) {
                let named = match crate::numbering::greek(c, true) {
                    Some(letters) => (n > 0).then(|| crate::numbering::alphabetic(n.into(), &letters)),
                    None => crate::numbering::sequence(n.into(), c),
                };
                if let Some(s) = named {
                    return s;
                }
            }
            let digits = decimal_token(&n.to_string(), token, opts);
            if opts.ordinal { format!("{digits}{}", ordinal_suffix(n)) } else { digits }
        }
    }
}

/// DIGITS under TOKEN: as wide as it and in its digits' family where it is
/// decimal digits, as they are where it is not (the token `1'); grouped.
fn decimal_token(digits: &str, token: &str, opts: &NumberOptions) -> String {
    let zero = token.chars().next().and_then(crate::numbering::family_zero).filter(|z| token.chars().all(|c| crate::numbering::family_zero(c) == Some(*z)));
    let width = zero.map_or(0, |_| token.chars().count());
    let padded = format!("{digits:0>width$}");
    let written = match zero {
        Some(z) if z != '0' => crate::numbering::in_family(&padded, z),
        _ => padded,
    };
    match &opts.grouping {
        Some((sep, size)) => group_digits(&written, sep, *size),
        None => written,
    }
}

/// XSLT 3.0 §12.4: MARKERS formatted by a picture already split into PREFIX, the
/// (token, separator-after) SEGMENTS, and SUFFIX — the engine's
/// FORMAT-XSL-NUMBERS: numbers beyond the tokens reuse the LAST token and
/// the last separator written (`.` when there is none). A picture with no
/// format token arrives as prefix = suffix = the picture and one segment
/// `1` (the printer splits it so).
pub fn format_numbers(markers: &[Marker], prefix: &str, segments: &[(&str, Option<&str>)], suffix: &str, opts: &NumberOptions) -> String {
    let mut out = String::from(prefix);
    let carry = segments.iter().filter_map(|(_, s)| *s).last().unwrap_or(".");
    let last = segments.last().copied().unwrap_or(("1", None));
    for (i, m) in markers.iter().enumerate() {
        let (tok, seg_sep) = segments.get(i).copied().unwrap_or(last);
        out.push_str(&match m {
            Marker::N(n) => format_token(*n, tok, opts),
            // Beyond u64: digits for a digit token and for roman (whose
            // range ends at 3999, as the engine's). An alphabetic or word
            // token prints digits here too, where the engine spells the
            // number — a known gap, unreached by the suite.
            Marker::Big(i) => decimal_token(&i.to_string(), tok, opts),
            Marker::Neg(v) => v.to_string(),
            Marker::NaN => "NaN".to_string(),
        });
        let sep = seg_sep.or(if i + 1 >= segments.len() { Some(carry) } else { None });
        if i + 1 < markers.len() {
            if let Some(s) = sep {
                out.push_str(s);
            }
        }
    }
    out.push_str(suffix);
    out
}

// ---- arithmetic (XPath 3.1 §3.5, F&O 3.1 §4.2) --------------------------

/// The binary arithmetic operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    IDiv,
    Mod,
}

fn overflow() -> XdmError {
    XdmError::new("FOAR0002", "numeric overflow beyond this kernel's integer or decimal range")
}

fn div_by_zero() -> XdmError {
    XdmError::new("FOAR0001", "division by zero")
}

/// An xs:untypedAtomic's cast to xs:double (XPath 3.1 §3.5): the XSD
/// double lexical space — INF, +INF, -INF, NaN, and NOT the Java-style
/// `Infinity` — or FORG0001. The engine's shared reader accepted
/// `Infinity` until 2026-09-24 and this mirrored it; both follow the XSD
/// lexical space now (SaxonJ-HE 13.0: FORG0001). `-0` keeps its sign —
/// Rust's parse already does, where the engine's integer-first reader had
/// to be taught.
fn untyped_to_boolean(s: &str) -> XdmResult<bool> {
    match s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        t => Err(XdmError::new("FORG0001", format!("cannot cast \"{t}\" to xs:boolean"))),
    }
}

pub fn untyped_to_double(s: &str) -> XdmResult<f64> {
    double_lexical(s)
}

/// The xs:double lexical form of S, or FORG0001 — the one reader behind
/// the untypedAtomic cast and fn:number alike.
fn double_lexical(s: &str) -> XdmResult<f64> {
    let t = s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
    match t {
        "NaN" => return Ok(f64::NAN),
        "INF" | "+INF" => return Ok(f64::INFINITY),
        "-INF" => return Ok(f64::NEG_INFINITY),
        _ => {}
    }
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    let lexical = !body.is_empty()
        && body.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        && body.chars().next().map(|c| c.is_ascii_digit() || c == '.').unwrap_or(false);
    match (lexical, t.parse::<f64>()) {
        (true, Ok(x)) => Ok(x),
        _ => Err(XdmError::new("FORG0001", format!("cannot cast \"{s}\" to xs:double"))),
    }
}

fn decimal_value(d: &crate::value::Decimal) -> f64 {
    d.to_f64()
}

/// One arithmetic operand, atomized (XPath 3.1 §3.5). Strict: empty → None, more
/// than one item XPTY0004, untyped cast to xs:double, a string or a
/// boolean XPTY0004. XPath 1.0 compatibility: empty → NaN, the first item,
/// and EVERY value through fn:number to xs:double.
fn arith_operand(seq: &[Item<'_>], compat: bool) -> XdmResult<Option<AtomicValue>> {
    if compat {
        return Ok(Some(AtomicValue::Double(match seq.first() {
            None => f64::NAN,
            Some(item) => match item.atomize()? {
                AtomicValue::Decimal(d) => decimal_value(&d),
                a => number(&a),
            },
        })));
    }
    let item = match seq {
        [] => return Ok(None),
        [one] => one,
        _ => return Err(XdmError::new("XPTY0004", "an arithmetic operand is a sequence of more than one item")),
    };
    match item.atomize()? {
        AtomicValue::UntypedAtomic(s) => Ok(Some(AtomicValue::Double(untyped_to_double(&s)?))),
        a @ (AtomicValue::Integer(_) | AtomicValue::Decimal(_) | AtomicValue::Double(_) | AtomicValue::Float(_)) => Ok(Some(a)),
        a => Err(XdmError::new("XPTY0004", format!("arithmetic is not defined for {}", a.type_name()))),
    }
}

/// A decimal at its MINIMAL scale — the engine's values carry no written
/// scale (a rational), so neither may these: the scale feeds the next
/// division's precision.
fn normalize(d: crate::value::Decimal) -> crate::value::Decimal {
    d.normalized()
}

/// D rounded to a multiple of 10^-P: an exact half toward positive
/// infinity (fn:round), or to the even neighbour (HALF_EVEN).
pub(crate) fn round_decimal(d: &crate::value::Decimal, p: i64, half_even: bool) -> crate::value::Decimal {
    let scale = d.scale as i64;
    if p >= scale {
        return d.clone();
    }
    // past every digit of D the answer is zero
    if scale - p > d.unscaled.abs().to_string().len() as i64 + 1 {
        return crate::value::Decimal::from_integer(0);
    }
    let r = d.unscaled.div_round(&Int::pow10((scale - p) as u32), half_even);
    if p >= 0 {
        crate::value::Decimal { unscaled: r, scale: p as u32 }.normalized()
    } else {
        crate::value::Decimal { unscaled: r.mul(&Int::pow10((-p) as u32)), scale: 0 }
    }
}

fn as_decimal(a: &AtomicValue) -> XdmResult<crate::value::Decimal> {
    Ok(match a {
        AtomicValue::Integer(i) => crate::value::Decimal::from_int(i),
        AtomicValue::Decimal(d) => normalize(d.clone()),
        _ => unreachable!("only integers and decimals reach decimal arithmetic"),
    })
}

/// Two decimals at a common scale.
fn aligned(a: &crate::value::Decimal, b: &crate::value::Decimal) -> (Int, Int, u32) {
    let scale = a.scale.max(b.scale);
    let x = a.unscaled.mul(&Int::pow10(scale - a.scale));
    let y = b.unscaled.mul(&Int::pow10(scale - b.scale));
    (x, y, scale)
}

/// A decimal result at its minimal scale. An integral decimal stays a
/// DECIMAL: only integer op integer is an integer (B.2).
fn decimal_result(unscaled: Int, scale: u32) -> AtomicValue {
    AtomicValue::Decimal(normalize(crate::value::Decimal { unscaled, scale }))
}

/// A / B as the engine's %DECIMAL-QUOTIENT: exact when it terminates
/// within max(18, scale(A)) digits, else rounded there, a tie toward zero.
fn decimal_quotient(a: crate::value::Decimal, b: crate::value::Decimal) -> XdmResult<AtomicValue> {
    if b.is_zero() {
        return Err(div_by_zero());
    }
    let scale = a.scale.max(18);
    // a/b = (a.u / 10^sa) / (b.u / 10^sb); at SCALE: a.u * 10^(scale - sa + sb) / b.u
    let n = a.unscaled.mul(&Int::pow10(scale - a.scale + b.scale));
    let (q, r) = n.div_rem(&b.unscaled).expect("b is not zero");
    let q = if r.abs().mul(&Int::from(2)) > b.unscaled.abs() {
        if n.is_negative() != b.is_negative() { q.sub(&Int::from(1)) } else { q.add(&Int::from(1)) }
    } else {
        q
    };
    Ok(decimal_result(q, scale))
}

fn double_op(x: f64, y: f64, op: Arith) -> XdmResult<AtomicValue> {
    Ok(AtomicValue::Double(match op {
        Arith::Add => x + y,
        Arith::Sub => x - y,
        Arith::Mul => x * y,
        Arith::Div => x / y,
        Arith::Mod => x % y,
        Arith::IDiv => {
            if y == 0.0 {
                return Err(div_by_zero());
            }
            if x.is_nan() || y.is_nan() || x.is_infinite() {
                return Err(XdmError::new("FOAR0002", "idiv of NaN or an infinity"));
            }
            return Ok(AtomicValue::Integer(Int::from_f64_trunc(x / y).ok_or_else(overflow)?));
        }
    }))
}

/// `A op B` (XPath 3.1 §3.5): the operands as `arith_operand` prepares
/// them, an empty one making the result empty; then B.2's promotion —
/// integer with integer stays integer (but div is a decimal), a decimal
/// makes it decimal, a double makes it double.
pub fn arith<'d>(a: &[Item<'_>], b: &[Item<'_>], op: Arith, compat: bool) -> XdmResult<Seq<'d>> {
    if !compat {
        if let Some(r) = temporal_arith(a, b, op)? {
            return Ok(r);
        }
    }
    let (x, y) = match (arith_operand(a, compat)?, arith_operand(b, compat)?) {
        (Some(x), Some(y)) => (x, y),
        _ => return Ok(Vec::new()),
    };
    use AtomicValue::*;
    let result = match (&x, &y) {
        (Double(_), _) | (_, Double(_)) => {
            let as_f64 = |v: &AtomicValue| match v {
                Decimal(d) => decimal_value(d),
                v => number(v),
            };
            double_op(as_f64(&x), as_f64(&y), op)?
        }
        // float with float, integer or decimal is float (B.2): computed in
        // double and rounded once to single, which is exact for + - * /
        (Float(_), _) | (_, Float(_)) => {
            let as_f32 = |v: &AtomicValue| -> f64 {
                match v {
                    Decimal(d) => decimal_value(d) as f32 as f64,
                    v => number(v) as f32 as f64,
                }
            };
            match double_op(as_f32(&x), as_f32(&y), op)? {
                Double(r) => Float(r as f32),
                other => other,
            }
        }
        (Integer(i), Integer(j)) => match op {
            Arith::Add => Integer(i.add(j)),
            Arith::Sub => Integer(i.sub(j)),
            Arith::Mul => Integer(i.mul(j)),
            Arith::Div => decimal_quotient(as_decimal(&x)?, as_decimal(&y)?)?,
            Arith::IDiv => Integer(i.div_rem(j).ok_or_else(div_by_zero)?.0),
            Arith::Mod => Integer(i.div_rem(j).ok_or_else(div_by_zero)?.1),
        },
        _ => {
            let (p, q) = (as_decimal(&x)?, as_decimal(&y)?);
            match op {
                Arith::Add | Arith::Sub | Arith::Mod | Arith::IDiv => {
                    let (m, n, scale) = aligned(&p, &q);
                    match op {
                        Arith::Add => decimal_result(m.add(&n), scale),
                        Arith::Sub => decimal_result(m.sub(&n), scale),
                        Arith::Mod => decimal_result(m.div_rem(&n).ok_or_else(div_by_zero)?.1, scale),
                        _ => Integer(m.div_rem(&n).ok_or_else(div_by_zero)?.0),
                    }
                }
                Arith::Mul => decimal_result(p.unscaled.mul(&q.unscaled), p.scale + q.scale),
                Arith::Div => decimal_quotient(p, q)?,
            }
        }
    };
    Ok(vec![Item::Atomic(result)])
}

fn is_temporal(a: &AtomicValue) -> bool {
    matches!(a, AtomicValue::Date(_) | AtomicValue::Time(_) | AtomicValue::DateTime(_) | AtomicValue::Duration(_))
}

/// Arithmetic with a date, a time or a duration on either side (F&O 3.1
/// §8.4, §9.7), or None when neither operand is one — the numeric rules
/// then apply. An empty operand makes the result empty.
fn temporal_arith<'d>(a: &[Item<'_>], b: &[Item<'_>], op: Arith) -> XdmResult<Option<Seq<'d>>> {
    use crate::duration::{self as dur, DurKind};
    use AtomicValue::*;
    let single = |s: &[Item<'_>]| -> XdmResult<Option<AtomicValue>> {
        match s {
            [one] => Ok(Some(one.atomize()?)),
            _ => Ok(None),
        }
    };
    let (x, y) = (single(a)?, single(b)?);
    let temporal = x.as_ref().is_some_and(is_temporal) || y.as_ref().is_some_and(is_temporal);
    if !temporal {
        return Ok(None);
    }
    let (x, y) = match (x, y) {
        (Some(x), Some(y)) => (x, y),
        _ if a.len() > 1 || b.len() > 1 => {
            return Err(XdmError::new("XPTY0004", "an arithmetic operand is a sequence of more than one item"))
        }
        _ => return Ok(Some(Vec::new())),
    };
    let what = "arithmetic";
    let factor = |v: &AtomicValue| -> XdmResult<Option<f64>> {
        Ok(match v {
            Integer(_) | Decimal(_) | Double(_) => Some(number(v)),
            UntypedAtomic(s) => Some(untyped_to_double(s)?),
            _ => None,
        })
    };
    let undefined = || XdmError::new("XPTY0004", format!("arithmetic is not defined between {} and {}", x.type_name(), y.type_name()));
    let sub = op == Arith::Sub;
    let r = match (&x, &y, op) {
        (Duration(p), Duration(q), Arith::Add | Arith::Sub) => Duration(dur::add(p, q, sub, what)?),
        (Duration(p), Duration(q), Arith::Div) => dur::ratio(p, q, what)?,
        (Duration(p), n, Arith::Mul) | (n, Duration(p), Arith::Mul) if p.kind != DurKind::Duration => {
            Duration(dur::multiply(p, factor(n)?.ok_or_else(undefined)?, what)?)
        }
        (Duration(p), n, Arith::Div) if p.kind != DurKind::Duration => Duration(dur::divide(p, factor(n)?.ok_or_else(undefined)?, what)?),
        (Date(v), Duration(d), Arith::Add | Arith::Sub) if d.kind != DurKind::Duration => Date(dur::shift(v, d, sub, false, what).map(date_part)?),
        (Duration(d), Date(v), Arith::Add) if d.kind != DurKind::Duration => Date(dur::shift(v, d, false, false, what).map(date_part)?),
        (DateTime(v), Duration(d), Arith::Add | Arith::Sub) if d.kind != DurKind::Duration => DateTime(dur::shift(v, d, sub, false, what)?),
        (Duration(d), DateTime(v), Arith::Add) if d.kind != DurKind::Duration => DateTime(dur::shift(v, d, false, false, what)?),
        (Time(v), Duration(d), Arith::Add | Arith::Sub) if d.kind == DurKind::DayTime => Time(dur::shift(v, d, sub, true, what)?),
        (Duration(d), Time(v), Arith::Add) if d.kind == DurKind::DayTime => Time(dur::shift(v, d, false, true, what)?),
        (Date(p), Date(q), Arith::Sub) | (DateTime(p), DateTime(q), Arith::Sub) | (Time(p), Time(q), Arith::Sub) => {
            Duration(dur::difference(p, q)?)
        }
        _ => return Err(undefined()),
    };
    Ok(Some(vec![Item::Atomic(r)]))
}

/// A date's value after arithmetic: the time of day dropped.
fn date_part(v: crate::value::DateTimeValue) -> crate::value::DateTimeValue {
    crate::value::DateTimeValue { hour: 0, minute: 0, second: 0, fraction: 0.0, ..v }
}

/// Unary minus / plus (XPath 3.1 §3.5): the operand as for a binary operator; minus
/// negates it in its own type (a double's zero keeps its sign: -0).
pub fn unary<'d>(a: &[Item<'_>], negate: bool, compat: bool) -> XdmResult<Seq<'d>> {
    let x = match arith_operand(a, compat)? {
        Some(x) => x,
        None => return Ok(Vec::new()),
    };
    let r = if !negate {
        x
    } else {
        match x {
            AtomicValue::Integer(i) => AtomicValue::Integer(i.neg()),
            AtomicValue::Decimal(d) => AtomicValue::Decimal(normalize(crate::value::Decimal { unscaled: d.unscaled.neg(), scale: d.scale })),
            AtomicValue::Double(f) => AtomicValue::Double(-f),
            AtomicValue::Float(f) => AtomicValue::Float(-f),
            other => other,
        }
    };
    Ok(vec![Item::Atomic(r)])
}

/// `A to B` (XPath 3.1 §3.4.1): each operand as an `xs:integer?` argument
/// — empty makes the result empty, an untyped value is CAST to xs:integer
/// (FORG0001), any other non-integer is XPTY0004; A > B is empty. Under
/// XPath 1.0 compatibility (COMPAT) an operand of several items is its
/// FIRST (§3.1.5.2's V[1]): `(1 to 5) to (3,4)` is 1 2 3 (backwards-042).
pub fn range<'d>(a: &[Item<'_>], b: &[Item<'_>], compat: bool) -> XdmResult<Seq<'d>> {
    let bound = |s: &[Item<'_>]| -> XdmResult<Option<Int>> {
        let item = match s {
            [] => return Ok(None),
            [one] => one,
            [first, ..] if compat => first,
            _ => return Err(XdmError::new("XPTY0004", "a range operand is a sequence of more than one item")),
        };
        match item.atomize()? {
            AtomicValue::Integer(i) => Ok(Some(i)),
            AtomicValue::UntypedAtomic(u) => Int::parse(u.trim())
                .map(Some)
                .ok_or(())
                .map_err(|_| XdmError::new("FORG0001", format!("cannot cast \"{u}\" to xs:integer"))),
            v => Err(XdmError::new("XPTY0004", format!("a range operand of type {} is not an xs:integer", v.type_name()))),
        }
    };
    match (bound(a)?, bound(b)?) {
        (Some(Int::Small(x)), Some(Int::Small(y))) if x <= y => Ok((x..=y).map(|i| Item::Atomic(AtomicValue::Integer(i.into()))).collect()),
        // past i64, member by member: a caller bounds the length first
        (Some(x), Some(y)) if x <= y => {
            let mut out = Vec::new();
            let mut i = x;
            while i <= y {
                out.push(Item::Atomic(AtomicValue::Integer(i.clone())));
                i = i.add(&Int::from(1));
            }
            Ok(out)
        }
        _ => Ok(Vec::new()),
    }
}

/// An xs:decimal literal: `unscaled × 10^(−scale)`.
pub fn decimal<'d>(unscaled: i128, scale: u8) -> Seq<'d> {
    decimal_of(crate::value::Decimal::new(unscaled, scale as u32))
}

/// An xs:decimal of any size, at its minimal scale.
pub fn decimal_of<'d>(d: crate::value::Decimal) -> Seq<'d> {
    vec![Item::Atomic(AtomicValue::Decimal(normalize(d)))]
}
