//! Sequence types as the wire carries them (`instance of`, `treat as`,
//! `cast as`, assert-type) and the matching rules (XPath 3.1 §2.5.5).
//!
//! The atomic type names are xdm-generated's ATOMIC_TYPES (the engine's
//! declared hierarchy, via tools/emit-rust.lisp); a name outside it is
//! XPST0051, an unbound prefix XPST0081 — both static, raised by
//! [`crate::plan::compile`].

use crate::ir::{Atom, Ir, IrNode};
use crate::plan::{CompileError, StaticContext};
use xdm::rt::Item;
use xdm::tree::NodeKind;
use xdm::value::StrType;
use xdm::AtomicValue;
use xdm::{XdmError, XdmResult};
use xdm_generated::atomic_types::{atomic_type, is_subtype};

pub const XS_NS: &str = "http://www.w3.org/2001/XMLSchema";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Occ {
    One,
    Opt,
    Star,
    Plus,
}

impl Occ {
    pub fn admits(self, n: usize) -> bool {
        match self {
            Occ::One => n == 1,
            Occ::Opt => n <= 1,
            Occ::Star => true,
            Occ::Plus => n >= 1,
        }
    }
}

/// A name test inside `element(N)` / `attribute(N)`.
#[derive(Clone, Debug, PartialEq)]
pub enum KindName {
    /// An unprefixed name: no namespace.
    Local(String),
    Q(String, String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum KindT {
    AnyNode,
    Element(Option<KindName>),
    Attribute(Option<KindName>),
    Text,
    Comment,
    Pi(Option<String>),
    Document(Option<Box<KindT>>),
    /// `namespace-node()`.
    Namespace,
    /// `element(N, T)` / `attribute(N, T)` with a type no node of an
    /// untyped tree carries: matches nothing.
    Nothing,
}

impl KindT {
    pub fn matches(&self, n: xdm::NodeRef<'_>) -> bool {
        let named = |want: &Option<KindName>| match want {
            None => true,
            Some(KindName::Local(l)) => n.name().is_some_and(|q| q.local.as_ref() == l && q.namespace.is_none()),
            Some(KindName::Q(ns, l)) => n.name().is_some_and(|q| q.local.as_ref() == l && q.namespace.as_deref().unwrap_or("") == ns),
        };
        match (self, n.kind()) {
            (KindT::AnyNode, _) => true,
            (KindT::Element(w), NodeKind::Element) => named(w),
            (KindT::Attribute(w), NodeKind::Attribute) => named(w),
            (KindT::Text, NodeKind::Text) => true,
            (KindT::Comment, NodeKind::Comment) => true,
            (KindT::Pi(None), NodeKind::ProcessingInstruction) => true,
            (KindT::Pi(Some(t)), NodeKind::ProcessingInstruction) => n.name().is_some_and(|q| q.local.as_ref() == t),
            (KindT::Document(None), NodeKind::Document) => true,
            (KindT::Namespace, NodeKind::Namespace) => true,
            (KindT::Nothing, _) => false,
            (KindT::Document(Some(e)), NodeKind::Document) => {
                let elements: Vec<_> = n.children().filter(|c| c.kind() == NodeKind::Element).collect();
                elements.len() == 1
                    && n.children().all(|c| matches!(c.kind(), NodeKind::Element | NodeKind::Comment | NodeKind::ProcessingInstruction))
                    && e.matches(elements[0])
            }
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ItemT {
    AnyItem,
    /// An atomic type by its xs: local name, interned in ATOMIC_TYPES.
    Atomic(&'static str),
    Node(KindT),
    /// `function(*)`.
    AnyFunction,
    /// `map(*)`, or `map(K, V)`.
    Map(Option<Box<(ItemT, SeqType)>>),
    /// `array(*)`, or `array(T)`.
    Array(Option<Box<SeqType>>),
    /// `function(P1, …) as R`: a typed function test.
    Function(Box<FnSig>),
    /// `enum('a', 'b', …)` (spec:xpath-40#id-enumeration-types “Enumeration Types”, cl plan-0341): an xs:string,
    /// or a value of a type derived from it, that is one of these — the
    /// engine's reading (xs:token('a') is one, xs:anyURI('a') is not).
    Enum(Vec<String>),
    /// `record(F as T, …)` (spec:xpath-40#id-record-test “Record Types”, cl plan-0341): a map whose
    /// keys are exactly the field names and each field's value of its type
    /// (the engine's grammar reads no optional field and no `, *'). None is
    /// `record(*)', which matches a LABELED record only (the engine's
    /// RECORD-TYPE-MATCHES-P) — none in this port, so no item.
    Record(Option<Vec<(String, SeqType)>>),
    /// `(T1 | T2 | …)` (spec:xpath-40#id-choice-item-types “Choice Item Types”, cl plan-0341): an item matching
    /// any alternative; coercion tries them in order.
    Choice(Vec<ItemT>),
    /// A function test read while the XQuery Update Facility is on — its
    /// `:updating-admits' mark (cl plan-0573) — and the test it marks,
    /// AnyFunction or Function: what its updating function assertion admits
    /// is asked by the matcher, function coercion and the subtype relation
    /// (XQUF 3.0 §2.3.2; cl plan-0603, CL's FUNCTION-TEST-ADMITS-ITEM-P).
    Asserted(Admits, Box<ItemT>),
}

/// What a function test's updating function assertion admits (XQUF 3.0
/// §2.3.2 Testing for an Updating Function; CL's
/// FUNCTION-TEST-UPDATING-ADMITS): simple functions only — no assertion,
/// %simple or %updating("prohibited") — both kinds, or updating ones only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admits {
    Simple,
    Both,
    Updating,
}

impl Admits {
    /// Does the test admit a function item that is UPDATING or not? A map,
    /// an array and every other item are simple (CL's
    /// FUNCTION-TEST-ADMITS-ITEM-P).
    pub fn admits(self, updating: bool) -> bool {
        match self {
            Admits::Simple => !updating,
            Admits::Updating => updating,
            Admits::Both => true,
        }
    }

    /// Is what SELF admits inside what B admits (CL's
    /// FUNCTION-TEST-SUBTYPE-P, decision 730)?
    pub fn within(self, b: Admits) -> bool {
        self == b || b == Admits::Both
    }
}

/// A function's type: its parameters' and its result's sequence types.
#[derive(Clone, Debug, PartialEq)]
pub struct FnSig {
    pub params: Vec<SeqType>,
    pub result: SeqType,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SeqType {
    /// None is `empty-sequence()`.
    pub item: Option<ItemT>,
    pub occ: Occ,
}

impl SeqType {
    /// Can it match only nodes with a type annotation no node of an untyped
    /// tree carries (`element(*, xs:integer)')? XSLT 3.0's XTSE1660 (cl
    /// plan-0715).
    pub fn typed_nodes_only(&self) -> bool {
        match &self.item {
            Some(ItemT::Node(KindT::Nothing)) => true,
            Some(ItemT::Node(KindT::Document(Some(k)))) => **k == KindT::Nothing,
            _ => false,
        }
    }

    pub fn matches(&self, seq: &[Item<'_>]) -> bool {
        self.matches_in(seq, None)
    }

    /// Matching with the dynamic context D that holds the evaluation's
    /// closures, which a typed function test needs to know an inline
    /// function's or a partial application's type.
    pub fn matches_in<'d>(&self, seq: &[Item<'d>], d: Option<&crate::ctx::Dyn<'d>>) -> bool {
        match &self.item {
            None => seq.is_empty(),
            Some(t) => self.occ.admits(seq.len()) && seq.iter().all(|i| t.matches_in(i, d)),
        }
    }

    /// `item()*`.
    /// Does a value converted to it hold atomic values alone?
    pub fn is_atomic(&self) -> bool {
        matches!(self.item, Some(ItemT::Atomic(_)))
    }

    pub fn any() -> SeqType {
        SeqType { item: Some(ItemT::AnyItem), occ: Occ::Star }
    }

    /// Is every value of SELF one of B (XPath 3.1 §2.5.6.1)?
    pub fn subtype_of(&self, b: &SeqType) -> bool {
        // xs:error has no value: xs:error? and xs:error* are the empty
        // sequence's type, xs:error and xs:error+ no sequence's
        if self.item == Some(ItemT::Atomic("error")) {
            return match self.occ {
                Occ::Opt | Occ::Star => SeqType { item: None, occ: Occ::One }.subtype_of(b),
                _ => true,
            };
        }
        let occ_sub = |x: Occ, y: Occ| match (x, y) {
            (_, Occ::Star) => true,
            (Occ::One, _) => true,
            (Occ::Opt, Occ::Opt) => true,
            (Occ::Plus, Occ::Plus) => true,
            _ => false,
        };
        match (&self.item, &b.item) {
            (None, None) => true,
            (None, Some(_)) => matches!(b.occ, Occ::Opt | Occ::Star),
            (Some(_), None) => false,
            (Some(x), Some(y)) => occ_sub(self.occ, b.occ) && x.subtype_of(y),
        }
    }
}

impl FnSig {
    /// Function subtyping (XPath 3.1 §2.5.6.2): the same arity, each of
    /// B's parameters a subtype of SELF's (contravariance), SELF's result a
    /// subtype of B's.
    pub fn subtype_of(&self, b: &FnSig) -> bool {
        self.params.len() == b.params.len() && b.params.iter().zip(&self.params).all(|(p, q)| p.subtype_of(q)) && self.result.subtype_of(&b.result)
    }
}

fn one(t: ItemT) -> SeqType {
    SeqType { item: Some(t), occ: Occ::One }
}

impl KindT {
    fn subtype_of(&self, b: &KindT) -> bool {
        match (self, b) {
            (KindT::Nothing, _) | (_, KindT::AnyNode) => true,
            (KindT::Element(_), KindT::Element(None)) | (KindT::Attribute(_), KindT::Attribute(None)) => true,
            (KindT::Element(Some(x)), KindT::Element(Some(y))) | (KindT::Attribute(Some(x)), KindT::Attribute(Some(y))) => x == y,
            (KindT::Document(_), KindT::Document(None)) => true,
            (KindT::Document(Some(x)), KindT::Document(Some(y))) => x.subtype_of(y),
            (KindT::Pi(_), KindT::Pi(None)) => true,
            (x, y) => x == y,
        }
    }
}

impl ItemT {
    /// Is every item of SELF one of B?
    pub fn subtype_of(&self, b: &ItemT) -> bool {
        let numeric = |t: &str| ["double", "float", "decimal"].iter().any(|n| is_subtype(t, n));
        match (self, b) {
            (_, ItemT::AnyItem) => true,
            (ItemT::AnyItem, _) => false,
            (ItemT::Choice(alts), b) => alts.iter().all(|t| t.subtype_of(b)),
            (a, ItemT::Choice(alts)) => alts.iter().any(|t| a.subtype_of(t)),
            // cl plan-0603: two marked tests compare by what they admit; an
            // unmarked side (a built-in's signature, item()'s function part)
            // leaves it to the rest, so function(*) stays the top of the
            // function types no query wrote (decision 730)
            (ItemT::Asserted(ma, a), ItemT::Asserted(mb, b)) => ma.within(*mb) && a.subtype_of(b),
            (ItemT::Asserted(_, a), b) => a.subtype_of(b),
            (a, ItemT::Asserted(_, b)) => a.subtype_of(b),
            (ItemT::Atomic(x), ItemT::Atomic(y)) => match (*x, *y) {
                ("error", _) => true,
                (_, "error") => false,
                (_, "anyAtomicType") => true,
                ("numeric", "numeric") => true,
                ("numeric", _) => false,
                (x, "numeric") => numeric(x),
                (x, y) => is_subtype(x, y),
            },
            (ItemT::Node(x), ItemT::Node(y)) => x.subtype_of(y),
            (ItemT::AnyFunction | ItemT::Function(_) | ItemT::Map(_) | ItemT::Array(_), ItemT::AnyFunction) => true,
            (ItemT::Function(f), ItemT::Function(g)) => f.subtype_of(g),
            (ItemT::Map(m), ItemT::Function(g)) => map_sig(m.as_deref()).subtype_of(g),
            (ItemT::Array(a), ItemT::Function(g)) => array_sig(a.as_deref()).subtype_of(g),
            (ItemT::Map(_), ItemT::Map(None)) | (ItemT::Array(_), ItemT::Array(None)) => true,
            (ItemT::Map(Some(x)), ItemT::Map(Some(y))) => x.0.subtype_of(&y.0) && x.1.subtype_of(&y.1),
            (ItemT::Array(Some(x)), ItemT::Array(Some(y))) => x.subtype_of(y),
            (ItemT::Enum(_), ItemT::Atomic(y)) => is_subtype("string", y),
            (ItemT::Enum(a), ItemT::Enum(b)) => a.iter().all(|v| b.contains(v)),
            (ItemT::Record(_), ItemT::Map(None) | ItemT::AnyFunction) => true,
            (ItemT::Record(a), ItemT::Record(b)) => a == b,
            _ => false,
        }
    }
}

/// A map as a function: function(xs:anyAtomicType) as V? (XPath 3.1
/// §2.5.6.2), V its value type.
fn map_sig(m: Option<&(ItemT, SeqType)>) -> FnSig {
    let result = match m {
        None => SeqType::any(),
        Some((_, v)) => SeqType { item: v.item.clone(), occ: match v.occ {
            Occ::One | Occ::Opt => Occ::Opt,
            _ => Occ::Star,
        } },
    };
    FnSig { params: vec![one(ItemT::Atomic("anyAtomicType"))], result }
}

/// An array as a function: function(xs:integer) as T.
fn array_sig(a: Option<&SeqType>) -> FnSig {
    FnSig { params: vec![one(ItemT::Atomic("integer"))], result: a.cloned().unwrap_or_else(SeqType::any) }
}

// ---- substantive disjointness (cl plan-0089; plan-0099 S4) -------------

/// Are A and B substantively disjoint (spec:xpath-40#id-implausible-coercions “Implausible Coercions” Implausible
/// Coercions: `Two sequence types are deemed to be substantively disjoint
/// if (a) neither is a subtype of the other … and (b) the only values that
/// are instances of both types are one or more of the following: The empty
/// sequence, (). The empty map, {}. The empty array, [].')? cl's
/// SEQUENCE-TYPES-SUBSTANTIVELY-DISJOINT-P over this crate's SeqType: (b)
/// fails when both admit one item that is neither {} nor [] and is an
/// instance of both item types, or two or more items of any common kind —
/// a sequence of two empty maps is none of the three (cl plan-0089 Q2, the
/// reading that does not raise). It asks about instances, not conversions,
/// so xs:integer and xs:double are disjoint (cl plan-0089's six booked
/// QT4 cases).
pub fn substantively_disjoint(a: &SeqType, b: &SeqType) -> bool {
    if a.subtype_of(b) || b.subtype_of(a) {
        return false;
    }
    let (Some(x), Some(y)) = (&a.item, &b.item) else { return true };
    let (alo, ahi) = count_bounds(a);
    let (blo, bhi) = count_bounds(b);
    let (lo, hi) = (alo.max(blo), ahi.min(bhi));
    let one = lo <= 1 && hi >= 1;
    let many = hi >= 2;
    !((one && items_overlap(x, y, true)) || (many && items_overlap(x, y, false)))
}

/// How many items a value of T may hold, (least, most), usize::MAX for
/// unbounded; xs:error's (uninhabited) item admits none.
fn count_bounds(t: &SeqType) -> (usize, usize) {
    if t.item.as_ref().map_or(true, uninhabited) {
        return (0, 0);
    }
    match t.occ {
        Occ::One => (1, 1),
        Occ::Opt => (0, 1),
        Occ::Star => (0, usize::MAX),
        Occ::Plus => (1, usize::MAX),
    }
}

fn uninhabited(t: &ItemT) -> bool {
    matches!(t, ItemT::Atomic("error") | ItemT::Node(KindT::Nothing))
}

/// Is some item an instance of both X and Y — with SUBSTANTIVE, one that
/// is not the empty map or the empty array?
fn items_overlap(x: &ItemT, y: &ItemT, substantive: bool) -> bool {
    use ItemT::*;
    if uninhabited(x) || uninhabited(y) {
        return false;
    }
    match (x, y) {
        (AnyItem, _) | (_, AnyItem) => true,
        (Choice(alts), other) | (other, Choice(alts)) => alts.iter().any(|t| items_overlap(t, other, substantive)),
        (Asserted(_, t), other) | (other, Asserted(_, t)) => items_overlap(t, other, substantive),
        (Atomic(p), Atomic(q)) => atomic_types_overlap(p, q),
        (Node(k), Node(l)) => node_kinds_overlap(k, l),
        (AnyFunction, AnyFunction | Function(_) | Map(_) | Array(_)) | (Function(_) | Map(_) | Array(_), AnyFunction) => true,
        // a function with item()* parameters and an xs:error result is an
        // instance of every function type of its arity (cl plan-0089 F3)
        (Function(f), Function(g)) => f.params.len() == g.params.len(),
        (Map(_) | Array(_), Function(g)) => container_function_overlap(x, g, substantive),
        (Function(g), Map(_) | Array(_)) => container_function_overlap(y, g, substantive),
        (Map(m), Map(n)) => !substantive || match (m, n) {
            (None, _) | (_, None) => true,
            (Some(m), Some(n)) => atomic_item_overlap(&m.0, &n.0) && sequences_intersect(&m.1, &n.1),
        },
        (Array(m), Array(n)) => !substantive || match (m, n) {
            (None, _) | (_, None) => true,
            (Some(m), Some(n)) => sequences_intersect(m, n),
        },
        (Enum(_), Atomic(q)) | (Atomic(q), Enum(_)) => atomic_types_overlap("string", q),
        (Enum(a), Enum(b)) => a.iter().any(|v| b.contains(v)),
        // a record is a map: its fields decide whether one is non-empty
        (Record(f), Map(_) | AnyFunction) | (Map(_) | AnyFunction, Record(f)) => !substantive || f.as_ref().map_or(true, |f| !f.is_empty()),
        (Record(f), Record(g)) => f == g && (!substantive || f.as_ref().map_or(true, |f| !f.is_empty())),
        _ => false,
    }
}

/// Do the map or array type C and the function type G share an instance
/// (a non-empty one when SUBSTANTIVE)? cl's %CONTAINER-FUNCTION-OVERLAP-P:
/// a map is an instance of function(P) as R when P ⊑ xs:anyAtomicType?
/// (the wider of the draft's two spellings, cl plan-0089 Q3), R admits ()
/// and every value is an instance of R; an array when P ⊑ xs:integer and
/// every member is one of R. Arity one only.
fn container_function_overlap(c: &ItemT, g: &FnSig, substantive: bool) -> bool {
    let [p] = &g.params[..] else { return false };
    match c {
        ItemT::Array(m) => {
            p.subtype_of(&one(ItemT::Atomic("integer")))
                && (!substantive || sequences_intersect(m.as_deref().unwrap_or(&SeqType::any()), &g.result))
        }
        ItemT::Map(m) => {
            p.subtype_of(&SeqType { item: Some(ItemT::Atomic("anyAtomicType")), occ: Occ::Opt })
                && (g.result.item.is_none() || matches!(g.result.occ, Occ::Opt | Occ::Star))
                && (!substantive || sequences_intersect(m.as_ref().map_or(&SeqType::any(), |m| &m.1), &g.result))
        }
        _ => false,
    }
}

/// Do two sequence types share a value, () included?
fn sequences_intersect(a: &SeqType, b: &SeqType) -> bool {
    let (alo, ahi) = count_bounds(a);
    let (blo, bhi) = count_bounds(b);
    let (lo, hi) = (alo.max(blo), ahi.min(bhi));
    if lo > hi {
        return false;
    }
    lo == 0 || matches!((&a.item, &b.item), (Some(x), Some(y)) if items_overlap(x, y, false))
}

fn atomic_item_overlap(x: &ItemT, y: &ItemT) -> bool {
    items_overlap(x, y, false)
}

/// Two atomic types share an instance when one derives from the other (an
/// atomic value has one type annotation, and the types form a tree);
/// xs:numeric is its three members.
fn atomic_types_overlap(p: &str, q: &str) -> bool {
    const NUMERIC: [&str; 3] = ["double", "float", "decimal"];
    match (p, q) {
        ("error", _) | (_, "error") => false,
        ("numeric", "numeric") => true,
        ("numeric", t) | (t, "numeric") => NUMERIC.iter().any(|n| atomic_types_overlap(n, t)),
        (p, q) => is_subtype(p, q) || is_subtype(q, p),
    }
}

/// Two node tests share a node when their kinds agree and their names (or
/// a document's element test) can.
fn node_kinds_overlap(k: &KindT, l: &KindT) -> bool {
    let key = |n: &KindName| match n {
        KindName::Local(l) => (String::new(), l.clone()),
        KindName::Q(ns, l) => (ns.clone(), l.clone()),
    };
    let names = |a: &Option<KindName>, b: &Option<KindName>| match (a, b) {
        (Some(a), Some(b)) => key(a) == key(b),
        _ => true,
    };
    match (k, l) {
        (KindT::Nothing, _) | (_, KindT::Nothing) => false,
        (KindT::AnyNode, _) | (_, KindT::AnyNode) => true,
        (KindT::Element(a), KindT::Element(b)) | (KindT::Attribute(a), KindT::Attribute(b)) => names(a, b),
        (KindT::Document(Some(e)), KindT::Document(Some(f))) => node_kinds_overlap(e, f),
        (KindT::Document(_), KindT::Document(_)) => true,
        (KindT::Pi(Some(a)), KindT::Pi(Some(b))) => a == b,
        (KindT::Pi(_), KindT::Pi(_)) => true,
        (k, l) => k == l,
    }
}

/// A generated signature's sequence type as this crate's.
pub fn from_generated(t: &xdm_generated::function_table::SequenceType) -> SeqType {
    use xdm_generated::function_table::{ItemType as G, NodeKindTest as K, Occurrence as O};
    let occ = match t.occurrence {
        O::One => Occ::One,
        O::Optional => Occ::Opt,
        O::ZeroOrMore => Occ::Star,
        O::OneOrMore => Occ::Plus,
    };
    let item = match t.item {
        G::AnyItem => Some(ItemT::AnyItem),
        G::EmptySequence => None,
        G::Node(None) => Some(ItemT::Node(KindT::AnyNode)),
        G::Node(Some(k)) => Some(ItemT::Node(match k {
            K::Document => KindT::Document(None),
            K::Element => KindT::Element(None),
            K::Attribute => KindT::Attribute(None),
            K::Text => KindT::Text,
            K::Comment => KindT::Comment,
            K::ProcessingInstruction => KindT::Pi(None),
        })),
        // element(Q), attribute(Q), document-node(element(Q)): the kind with
        // its name (cl plan-0105 S3; analyze-string's result, csv-to-xml's)
        G::NamedNode { kind, namespace_uri, local_name } => {
            let name = || Some(if namespace_uri.is_empty() { KindName::Local(local_name.into()) } else { KindName::Q(namespace_uri.into(), local_name.into()) });
            Some(ItemT::Node(match kind {
                K::Element => KindT::Element(name()),
                K::Attribute => KindT::Attribute(name()),
                K::Document => KindT::Document(Some(Box::new(KindT::Element(name())))),
                // no other kind test names a node; none is emitted
                K::Text => KindT::Text,
                K::Comment => KindT::Comment,
                K::ProcessingInstruction => KindT::Pi(Some(local_name.into())),
            }))
        }
        G::Atomic(n) => Some(ItemT::Atomic(atomic_type(n).map(|t| t.name).unwrap_or(n))),
        G::FunctionWildcard => Some(ItemT::AnyFunction),
        G::FunctionTyped { params, result } => Some(ItemT::Function(Box::new(FnSig { params: params.iter().map(from_generated).collect(), result: from_generated(result) }))),
        G::MapWildcard => Some(ItemT::Map(None)),
        G::MapTyped { key, value } => Some(ItemT::Map(Some(Box::new((ItemT::Atomic(atomic_type(key).map(|t| t.name).unwrap_or(key)), from_generated(value)))))),
        G::ArrayWildcard => Some(ItemT::Array(None)),
        G::ArrayTyped { member } => Some(ItemT::Array(Some(Box::new(from_generated(member))))),
        // Emitter 5's members (cl plan-0149; taken by cl plan-0219), each
        // read as the nearest type this crate's ItemT has, as plan-0134's
        // carried rows read them before the export carried them:
        // a map keyed by a choice or an enumeration, by the key's widest
        // atomic type (as function_choice_40 reads fn:replace's $groups);
        G::MapKeyed { key, value } => Some(ItemT::Map(Some(Box::new((ItemT::Atomic(widest_atomic(key)), from_generated(value)))))),
        // a choice by its one alternative, else the alternatives' widest
        // atomic type, else item() — wider, so a function type over it finds
        // fewer pairs disjoint and refuses nothing cl admits (the call door
        // reads a choice alternative by alternative: funcs::resolve_params);
        G::Choice([one]) => from_generated(&xdm_generated::function_table::SequenceType { item: *one, occurrence: O::One }).item,
        G::Choice(alts) if alts.iter().all(|a| matches!(a, G::Atomic(_) | G::Enum(_))) => Some(ItemT::Atomic("anyAtomicType")),
        G::Choice(_) => Some(ItemT::AnyItem),
        // an enumeration, an xs:string (its values the call door's);
        G::Enum(_) => Some(ItemT::Atomic("string")),
        // a labeled record, a map (this crate's ItemT has no record type;
        // the call door holds one field by field, xdm::rt::records);
        G::NamedRecord { .. } => Some(ItemT::Map(None)),
        // 4.0's node(), a GNode: the port's nodes are XNodes, so any node;
        G::GNode => Some(ItemT::Node(KindT::AnyNode)),
        // a JNode, which this crate's ItemT has not: item() (the call door
        // holds an argument to the JNode type itself, xdm's item_matches;
        // cl plan-0234, David's decision 351);
        G::JNode { .. } => Some(ItemT::AnyItem),
        // F&O 3.1's none, fn:error's result: item()*, as plan-0134's carried
        // rows read it.
        G::NoneType => return SeqType { item: Some(ItemT::AnyItem), occ: Occ::Star },
    };
    SeqType { item, occ }
}

/// A map key's item type as one atomic type: an atomic type its own, an
/// enumeration xs:string, any other (a choice) xs:anyAtomicType.
fn widest_atomic(t: &xdm_generated::function_table::ItemType) -> &'static str {
    use xdm_generated::function_table::ItemType as G;
    match t {
        G::Atomic(n) => atomic_type(n).map(|t| t.name).unwrap_or(n),
        G::Enum(_) => "string",
        _ => "anyAtomicType",
    }
}

/// The dynamic type of an atomic value, by its xs: local name.
pub fn type_local(a: &xdm::AtomicValue) -> &'static str {
    a.type_name().strip_prefix("xs:").unwrap_or("anyAtomicType")
}

impl ItemT {
    pub fn matches(&self, i: &Item<'_>) -> bool {
        self.matches_in(i, None)
    }

    pub fn matches_in<'d>(&self, i: &Item<'d>, d: Option<&crate::ctx::Dyn<'d>>) -> bool {
        match (self, i) {
            // cl plan-0603: XQUF 3.0 §2.3.2, `A FunctionTest without an
            // updating function assertion only matches simple functions'
            (ItemT::Asserted(m, t), i) => m.admits(crate::ctx::is_updating_in(i, d)) && t.matches_in(i, d),
            (ItemT::Function(g), Item::Function(f)) => crate::ctx::signature(f, d).is_some_and(|s| s.subtype_of(g)),
            // a map is function(xs:anyAtomicType) as V?, its values V, and
            // an array function(xs:integer) as T, its members T (§2.5.6.2)
            (ItemT::Function(g), Item::Map(m)) => {
                g.params.len() == 1
                    && g.params[0].subtype_of(&one(ItemT::Atomic("anyAtomicType")))
                    && (g.result.item.is_none() || matches!(g.result.occ, Occ::Opt | Occ::Star))
                    && m.entries.iter().all(|(_, v)| g.result.matches_in(v, d))
            }
            (ItemT::Function(g), Item::Array(a)) => g.params.len() == 1 && g.params[0].subtype_of(&one(ItemT::Atomic("integer"))) && a.iter().all(|m| g.result.matches_in(m, d)),
            (ItemT::AnyItem, _) => true,
            (ItemT::Atomic("numeric"), Item::Atomic(a)) => ["double", "float", "decimal"].iter().any(|n| is_subtype(type_local(a), n)),
            (ItemT::Atomic("error"), _) => false,
            (ItemT::Atomic(t), Item::Atomic(a)) => is_subtype(type_local(a), t),
            (ItemT::Node(k), Item::Node(n)) => k.matches(*n),
            (ItemT::AnyFunction, Item::Function(_)) => true,
            (ItemT::Enum(values), Item::Atomic(AtomicValue::String(s, _))) => values.iter().any(|v| **v == **s),
            (ItemT::Choice(alts), i) => alts.iter().any(|t| t.matches_in(i, d)),
            (ItemT::Record(Some(fields)), Item::Map(m)) => {
                m.entries.len() == fields.len()
                    && fields.iter().all(|(f, t)| m.get(&AtomicValue::String(f.as_str().into(), StrType::Str)).is_some_and(|v| t.matches_in(v, d)))
            }
            _ => crate::eval::extra_item_matches(self, i, d),
        }
    }
}

fn plain(ir: &Ir) -> Option<&str> {
    match ir {
        Ir::Atom(Atom::Str(s)) => Some(s),
        Ir::Node(n) if n.name() == "literal" => match n.args.first() {
            Some(Ir::Atom(Atom::Str(s))) => Some(s),
            _ => None,
        },
        _ => None,
    }
}

fn node(ir: &Ir) -> Result<&IrNode, CompileError> {
    ir.node().ok_or_else(|| CompileError::not_yet("missing head", "a type that is not a node"))
}

/// `(:atomic-type prefix local)`: the xs: local name, or XPST0081 for a
/// prefix the static context does not bind, XPST0051 for a name that is
/// not an atomic type.
pub fn atomic_type_name(n: &IrNode, sc: &StaticContext) -> Result<&'static str, CompileError> {
    let local = n.args.last().and_then(plain).ok_or_else(|| CompileError::not_yet("missing head", "atomic-type without a name"))?;
    let uri = match n.resolved() {
        Some(Ok(u)) => u.to_string(),
        Some(Err(p)) => return Err(CompileError::Static(XdmError::new("XPST0081", format!("the prefix {p} is not bound")))),
        None => match n.args.first().and_then(plain) {
        Some(p) if n.args.len() > 1 => sc.namespace(p).ok_or_else(|| CompileError::Static(XdmError::new("XPST0081", format!("the prefix {p} is not bound"))))?.to_string(),
        // no prefix: the default element/type namespace, none here
        _ => String::new(),
        },
    };
    if uri != XS_NS {
        return Err(CompileError::Static(XdmError::new("XPST0051", format!("Q{{{uri}}}{local} is not an atomic type"))));
    }
    // xs:numeric, XPath 3.1's built-in union of double, float and decimal
    // (§2.5.1), is not among the declared atomic types
    if local == "numeric" {
        return Ok("numeric");
    }
    // xs:error, XSD 1.1's union of no member types: no value is one
    if local == "error" {
        return Ok("error");
    }
    match atomic_type(local) {
        Some(t) => Ok(t.name),
        None => Err(CompileError::Static(XdmError::new("XPST0051", format!("xs:{local} is not an atomic type")))),
    }
}

/// `(:seq-type item occurrence?)`.
pub fn seq_type(ir: &Ir, sc: &StaticContext) -> Result<SeqType, CompileError> {
    let n = node(ir)?;
    if n.name() != "seq-type" {
        return Err(CompileError::not_yet("missing head", format!("{} as a sequence type", n.name())));
    }
    let occ = match n.args.get(1).and_then(Ir::node).map(|o| o.name()) {
        None => Occ::One,
        Some("?") => Occ::Opt,
        Some("*") => Occ::Star,
        Some("+") => Occ::Plus,
        Some(other) => return Err(CompileError::not_yet("missing head", format!("occurrence {other}"))),
    };
    let item = item_type(n.args.first().ok_or_else(|| CompileError::not_yet("missing head", "empty seq-type"))?, sc)?;
    Ok(SeqType { item, occ })
}

/// An item type; None for `empty-sequence()`.
pub fn item_type(ir: &Ir, sc: &StaticContext) -> Result<Option<ItemT>, CompileError> {
    let n = node(ir)?;
    Ok(Some(match n.name() {
        "atomic-type" => ItemT::Atomic(atomic_type_name(n, sc)?),
        "kind-test" => {
            let kind = n.args.first().and_then(Ir::node).map(|k| k.name()).unwrap_or("");
            match kind {
                "item" => ItemT::AnyItem,
                "empty-sequence" => return Ok(None),
                _ => ItemT::Node(kind_test_node(n, sc)?),
            }
        }
        // an annotated test (`%a function(*)`, XQuery 3.1 §2.5.5.7): the
        // annotations, written last, do not change the type
        "function-test" => {
            let test = match strip_annotations(strip_updating_admits(&n.args)) {
                [w] if w.node().is_some_and(|k| k.name() == "wildcard") => ItemT::AnyFunction,
                [params, result] => {
                    let ps = match params {
                        Ir::List(l) => l.iter().map(|p| seq_type(p, sc)).collect::<Result<Vec<_>, _>>()?,
                        Ir::Node(e) if e.name() == "empty-sequence" => Vec::new(),
                        _ => return Err(CompileError::not_yet("missing head", "function-test parameters")),
                    };
                    ItemT::Function(Box::new(FnSig { params: ps, result: seq_type(result, sc)? }))
                }
                _ => return Err(CompileError::not_yet("missing head", "function-test shape")),
            };
            match updating_admits(&n.args) {
                Some(m) => ItemT::Asserted(m, Box::new(test)),
                None => test,
            }
        }
        "map-test" => match n.args.as_slice() {
            [] => ItemT::Map(None),
            [k, v] => {
                let key = item_type(k, sc)?.ok_or_else(|| CompileError::not_yet("type rule", "map key empty-sequence()"))?;
                ItemT::Map(Some(Box::new((key, seq_type(v, sc)?))))
            }
            _ => return Err(CompileError::not_yet("missing head", "map-test shape")),
        },
        "array-test" => match n.args.as_slice() {
            [] => ItemT::Array(None),
            [t] => ItemT::Array(Some(Box::new(seq_type(t, sc)?))),
            _ => return Err(CompileError::not_yet("missing head", "array-test shape")),
        },
        // (:choice-type T1 T2 …), PARSE:CHOICE-ITEM-TYPE: nested as written
        "choice-type" => ItemT::Choice(n.args.iter().map(|t| item_type(t, sc)?.ok_or_else(|| CompileError::not_yet("type rule", "empty-sequence() in a choice"))).collect::<Result<_, _>>()?),
        // (:enum-type (:literal V) …), PARSE:ENUMERATION-TYPE
        "enum-type" => ItemT::Enum(n.args.iter().map(|v| plain(v).map(str::to_string).ok_or_else(|| CompileError::not_yet("missing head", "enum-type shape"))).collect::<Result<_, _>>()?),
        // (:record-type FIELD …), each field as the exporter writes a name
        // list: a call named F, its one argument F's sequence type;
        // (:record-type :wildcard) is record(*)
        "record-type" => match n.args.as_slice() {
            [w] if w.node().is_some_and(|w| w.name() == "wildcard") => ItemT::Record(None),
            fields => ItemT::Record(Some(
                fields
                    .iter()
                    .map(|f| match f.node() {
                        Some(c) if c.call.is_some() && c.args.len() == 1 => Ok((c.call.as_ref().unwrap().local.clone(), seq_type(&c.args[0], sc)?)),
                        _ => Err(CompileError::not_yet("missing head", "record-type field shape")),
                    })
                    .collect::<Result<_, _>>()?,
            )),
        },
        other => return Err(CompileError::not_yet("missing head", format!("item type {other}"))),
    }))
}

/// A kind test's node kind and its optional name. The exporter writes the
/// name of `element(a)` — a list of name tests in the IR — as a call node
/// named `a` with no arguments (its generic walker reads the list's string
/// head as a function name); that spelling is read back as the name.
pub fn kind_test(kind: &str, rest: &[Ir]) -> Result<KindT, CompileError> {
    let name = |rest: &[Ir]| -> Result<Option<KindName>, CompileError> {
        match rest.first() {
            None => Ok(None),
            Some(Ir::Node(c)) if c.call.is_some() && c.args.is_empty() => Ok(Some(KindName::Local(c.call.as_ref().unwrap().local.clone()))),
            Some(other) => match plain(other) {
                Some(s) => Ok(Some(KindName::Local(s.to_string()))),
                None => Err(CompileError::not_yet("missing head", "a kind test's name form")),
            },
        }
    };
    Ok(match kind {
        "node" => KindT::AnyNode,
        // XPath 4.0's xnode() (spec:xpath-40#node-types “Node Types”): any
        // XNode — every node this port has, which holds no JNode (cl
        // plan-0360; David's decision 351)
        "xnode" => KindT::AnyNode,
        "text" => KindT::Text,
        "comment" => KindT::Comment,
        "element" => KindT::Element(name(rest)?),
        "attribute" => KindT::Attribute(name(rest)?),
        "processing-instruction" => KindT::Pi(rest.first().and_then(plain).map(str::to_string)),
        "document-node" => match rest.first().and_then(Ir::node) {
            None => KindT::Document(None),
            Some(inner) if inner.name() == "kind-test" => {
                let k = inner.args.first().and_then(Ir::node).map(|k| k.name()).unwrap_or("");
                KindT::Document(Some(Box::new(kind_test(k, &inner.args[1..])?)))
            }
            Some(_) => return Err(CompileError::not_yet("missing head", "document-node() content")),
        },
        "namespace-node" => KindT::Namespace,
        "schema-element" | "schema-attribute" => return Err(CompileError::Static(XdmError::new("XPST0008", format!("{kind}(): no schema declares the name")))),
        other => return Err(CompileError::not_yet("missing head", format!("kind test {other}()"))),
    })
}

/// A version-2 kind test node: `{"h":"kind-test","a":[{"h":kind}], …}` with
/// its name, type, inner test or target as fields (KIND-TEST-JSON). A node
/// without them is version 1's spelling, read by [`kind_test`].
///
/// The tree is untyped: an element is annotated xs:untyped, an attribute
/// xs:untypedAtomic, so `element(N, T)` matches when T is one of their
/// supertypes and nothing otherwise; a type outside xs: is not among the
/// in-scope schema types (XPST0008), and so is any element or attribute
/// declaration `schema-element(N)` names (there is no schema).
pub fn kind_test_node(t: &IrNode, sc: &StaticContext) -> Result<KindT, CompileError> {
    let kind = t.args.first().and_then(Ir::node).map(|k| k.name()).unwrap_or("");
    if t.fields.is_empty() || kind.is_empty() {
        return kind_test(kind, &t.args[1..]);
    }
    let qname = |j: &crate::json::Json| -> Result<Option<KindName>, CompileError> {
        if j.as_str() == Some("*") {
            return Ok(None);
        }
        let q = Ir::decode(j).map_err(|e| CompileError::not_yet("missing head", format!("kind test name {e:?}")))?;
        let q = q.node().filter(|q| q.name() == "qname").ok_or_else(|| CompileError::not_yet("missing head", "a kind test's name form"))?;
        let local = q.args.get(1).and_then(plain).ok_or_else(|| CompileError::not_yet("missing head", "qname shape"))?;
        let uri = match q.resolved() {
            Some(Ok(u)) => u.to_string(),
            Some(Err(p)) => return Err(CompileError::Static(XdmError::new("XPST0081", format!("the prefix {p} is not bound")))),
            None => {
                let p = q.args.first().and_then(plain).unwrap_or("");
                if p.is_empty() { String::new() } else { sc.namespace(p).ok_or_else(|| CompileError::Static(XdmError::new("XPST0081", format!("the prefix {p} is not bound"))))?.to_string() }
            }
        };
        Ok(Some(KindName::Q(uri, local.to_string())))
    };
    // the exporter's KIND-TEST-JSON wrote a PREFIXED name as "type" when no
    // "name" preceded it (element(j:map)) until plan-0021 (plan-0018 Q3),
    // which writes it as "name": a lone "type", read as the name, is only
    // met in an export written before (cl-xml-vocabularies c6483250)
    let lone_type = t.field("name").is_none() && t.field("type").is_some();
    // `element(N, T)' with T unprefixed: the writer names both "name"
    // (KIND-TEST-JSON's ambiguous key, decoded by position meanwhile: the
    // second is the type — plan-0034 S2, the coordinator's answer 4)
    let names: Vec<&crate::json::Json> = t.fields.iter().filter(|(k, _)| k == "name").map(|(_, v)| v).collect();
    let second_name = if names.len() == 2 && t.field("type").is_none() { Some(names[1]) } else { None };
    let name = match t.field("name").or(if lone_type { t.field("type") } else { None }) {
        Some(j) => qname(j)?,
        None => None,
    };
    if matches!(kind, "schema-element" | "schema-attribute") {
        // the name, read above from "name" (or, in an export written before
        // plan-0021, from "type"): an unbound prefix first (XPST0081), then
        // the missing declaration
        if let Some(j) = t.field("type") {
            qname(j)?;
        }
        return Err(CompileError::Static(XdmError::new("XPST0008", format!("{kind}(): no schema declares the name"))));
    }
    if let Some(ty) = t.field("type").filter(|_| !lone_type).or(second_name) {
        let Some(KindName::Q(uri, local)) = qname(ty)? else { return Err(CompileError::not_yet("missing head", "a kind test's type")) };
        if uri != XS_NS {
            return Err(CompileError::Static(XdmError::new("XPST0008", format!("Q{{{uri}}}{local} is not an in-scope schema type"))));
        }
        let fits = match kind {
            "element" => matches!(local.as_str(), "untyped" | "anyType"),
            _ => matches!(local.as_str(), "untypedAtomic" | "anyAtomicType" | "anySimpleType" | "anyType"),
        };
        if atomic_type(&local).is_none() && !matches!(local.as_str(), "untyped" | "anyType" | "anySimpleType") {
            return Err(CompileError::Static(XdmError::new("XPST0008", format!("xs:{local} is not an in-scope schema type"))));
        }
        if !fits {
            return Ok(KindT::Nothing);
        }
    }
    Ok(match kind {
        "element" => KindT::Element(name),
        "attribute" => KindT::Attribute(name),
        // XPath 3.1 §2.5.5 (KindTest): `If the string literal is not an
        // NCName after whitespace normalization, a static error is raised
        // [err:XPTY0004]'
        "processing-instruction" => match t.field_str("target").map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")) {
            Some(target) if !crate::types::is_ncname_text(&target) => return Err(CompileError::Static(XdmError::new("XPTY0004", format!("processing-instruction(\"{target}\"): not an NCName")))),
            target => KindT::Pi(target),
        },
        "document-node" => match t.field("inner") {
            None => KindT::Document(None),
            Some(j) => {
                let inner = Ir::decode(j).map_err(|e| CompileError::not_yet("missing head", format!("document-node() content {e:?}")))?;
                let inner = inner.node().filter(|n| n.name() == "kind-test").ok_or_else(|| CompileError::not_yet("missing head", "document-node() content"))?;
                KindT::Document(Some(Box::new(kind_test_node(inner, sc)?)))
            }
        },
        other => kind_test(other, &[])?,
    })
}

/// `(:single-type (:enum-type V …) :optional?)`: an enumeration as a cast
/// target (spec:xpath-40#id-enumeration-types “Enumeration Types”, cl plan-0341), its values and whether `?' was
/// written; None for any other target.
pub fn enum_single_type(ir: &Ir, sc: &StaticContext) -> Result<Option<(Vec<String>, bool)>, CompileError> {
    let n = node(ir)?;
    let Some(t) = n.args.first().filter(|t| n.name() == "single-type" && t.node().is_some_and(|t| t.name() == "enum-type")) else { return Ok(None) };
    let Some(ItemT::Enum(values)) = item_type(t, sc)? else { return Ok(None) };
    Ok(Some((values, n.args.get(1).and_then(Ir::node).is_some_and(|o| o.name() == "optional"))))
}

/// `(:single-type T :optional?)` for a cast target XPath 4.0 adds that is
/// no type name — an array, map or record type, or a choice of generalized
/// atomic types (PARSER:CAST-TARGET; cl plan-0360): the item type and
/// whether `?` was written, None for a type name or an enumeration (whose
/// readings are [`single_type`]'s and [`enum_single_type`]'s). A choice with
/// an alternative that is no generalized atomic type, or names xs:NOTATION
/// or xs:anyAtomicType, is XPST0080 (spec:xpath-40#id-cast “Cast”: `If the
/// target type is not in one of the categories listed, then a static error
/// is raised [err:XPST0080]'; EVAL::CAST-TO-ITEM-TYPE's EXTRACT-SINGLE-TYPE
/// of each alternative named).
pub fn cast_item_target(ir: &Ir, sc: &StaticContext) -> Result<Option<(ItemT, bool)>, CompileError> {
    let n = node(ir)?;
    let Some(t) = n.args.first().and_then(Ir::node).filter(|t| n.name() == "single-type" && matches!(t.name(), "array-test" | "map-test" | "record-type" | "choice-type")) else { return Ok(None) };
    let Some(target) = item_type(n.args.first().unwrap(), sc)? else { return Ok(None) };
    if t.name() == "choice-type" {
        for alt in alternatives(&target) {
            match alt {
                ItemT::Atomic("NOTATION" | "anyAtomicType") => return Err(CompileError::Static(XdmError::new("XPST0080", "a choice item type naming xs:NOTATION or xs:anyAtomicType is not a permitted target type for cast or castable"))),
                ItemT::Atomic(_) | ItemT::Enum(_) => {}
                _ => return Err(CompileError::Static(XdmError::new("XPST0080", "a choice item type with an alternative that is not a generalized atomic type is not a permitted target type for cast or castable"))),
            }
        }
    }
    Ok(Some((target, n.args.get(1).and_then(Ir::node).is_some_and(|o| o.name() == "optional"))))
}

/// EVAL::ITEM-TYPE-ALTERNATIVES: a choice's members, a choice among them
/// flattened into its own, an enumeration of several values one singleton
/// enumeration per value, any other item type itself.
fn alternatives(t: &ItemT) -> Vec<ItemT> {
    match t {
        ItemT::Choice(alts) => alts.iter().flat_map(alternatives).collect(),
        ItemT::Enum(values) if values.len() > 1 => values.iter().map(|v| ItemT::Enum(vec![v.clone()])).collect(),
        other => vec![other.clone()],
    }
}

/// `VALUE cast as TARGET?` for a TARGET [`cast_item_target`] reads:
/// EVAL::CAST-TO-ITEM-TYPE. A choice of generalized atomic types is
/// spec:xpath-40#casting-to-atomic “Casting to a Generalized Atomic Type”
/// (the operand atomized, its cardinality judged, the one atomic item cast
/// to the first alternative it can be, CAST-ATOM-TO-ALTERNATIVES); an array
/// type spec:xpath-40#casting-to-array “Casting to an Array Type”, a map
/// type spec:xpath-40#casting-to-map “Casting to a Map Type” and a record
/// type spec:xpath-40#casting-to-record “Casting to a Record Type”: the one
/// array, map or record cast member by member, entry by entry or field by
/// field ([`cast_to_sequence_type`]), the empty sequence without `?' and
/// anything else XPTY0004.
pub fn cast_to_item_type<'d>(value: Vec<Item<'d>>, target: &ItemT, optional: bool, ns: &xdm::rt::StaticNs<'_>, d: &crate::ctx::Dyn<'d>) -> XdmResult<Vec<Item<'d>>> {
    use xdm::rt::{XMap, Item as I};
    let what = match target {
        ItemT::Array(_) => "an array type",
        ItemT::Map(_) => "a map type",
        ItemT::Record(_) => "a record type",
        _ => "a choice or enumeration type",
    };
    // a type name, a map's key type or a member's: the cast itself, its
    // own errors raised (APPLY-CAST-EXPRESSION)
    if let ItemT::Atomic(name) = target {
        return crate::funcs::cast_expr(value, name, optional, ns);
    }
    if let ItemT::Choice(_) | ItemT::Enum(_) = target {
        let atoms = crate::funcs::atomize(value)?;
        return match atoms.len() {
            0 if optional => Ok(Vec::new()),
            0 => Err(XdmError::new("XPTY0004", format!("cast as {what}: the empty sequence where one value is required"))),
            1 => cast_atom_to_alternatives(atoms.into_iter().next().unwrap(), target, ns, d).map(|i| vec![i]),
            n => Err(XdmError::new("XPTY0004", format!("cast as {what}: {n} items where one is required"))),
        };
    }
    if value.is_empty() {
        return if optional { Ok(Vec::new()) } else { Err(XdmError::new("XPTY0004", format!("cast as {what}: empty sequence not allowed"))) };
    }
    match (target, value.as_slice()) {
        (ItemT::Array(None), [I::Array(_)]) => Ok(value),
        (ItemT::Array(Some(st)), [I::Array(a)]) => {
            let members = a.iter().map(|m| cast_to_sequence_type(m.clone(), st, ns, d)).collect::<XdmResult<Vec<_>>>()?;
            Ok(vec![xdm::rt::array_item(members)])
        }
        (ItemT::Array(_), _) => Err(XdmError::new("XPTY0004", "cast as an array type: the operand is not one array")),
        (ItemT::Map(None), [I::Map(_)]) => Ok(value),
        (ItemT::Map(Some(kv)), [I::Map(m)]) => {
            let (kt, vt) = &**kv;
            let mut out = XMap::default();
            for (k, v) in &m.entries {
                let key = I::Atomic(k.clone());
                let key = if kt.matches_in(&key, Some(d)) {
                    k.clone()
                } else {
                    match cast_to_item_type(vec![key], kt, false, ns, d)?.as_slice() {
                        [I::Atomic(a)] => a.clone(),
                        _ => return Err(XdmError::new("XPTY0004", "cast as a map type: a key that does not cast to one atomic item")),
                    }
                };
                out.put(key, cast_to_sequence_type(v.clone(), vt, ns, d)?);
            }
            if out.entries.len() < m.entries.len() {
                return Err(XdmError::new("XQDY0137", "cast as a map type: two keys of the operand are cast to one key"));
            }
            Ok(vec![xdm::rt::map_item(out)])
        }
        (ItemT::Map(_), _) => Err(XdmError::new("XPTY0004", "cast as a map type: the operand is not one map")),
        // record(*) takes a labeled record alone, which this port has none of
        (ItemT::Record(None), _) => Err(XdmError::new("XPTY0004", "cast as a record type: the operand is not one record")),
        (ItemT::Record(Some(fields)), [I::Map(m)]) => {
            // %CAST-RECORD-PRODUCT, a record type without a label: the
            // retained entries in the operand's order, then the added fields
            // in the order of their declarations
            let mut pairs: Vec<(String, Vec<Item<'d>>, bool)> = Vec::new();
            for (name, st) in fields {
                let key = AtomicValue::string(name);
                let v = match m.get(&key) {
                    Some(v) if st.matches_in(v, Some(d)) => (v.clone(), true),
                    Some(v) => (cast_to_sequence_type(v.clone(), st, ns, d)?, true),
                    None if st.matches_in(&[], Some(d)) => (Vec::new(), false),
                    None => return Err(XdmError::new("XPTY0004", format!("cast as a record type: the operand has no entry for the field {name:?}, which may not be empty"))),
                };
                pairs.push((name.clone(), v.0, v.1));
            }
            let mut out = XMap::default();
            for (k, _) in &m.entries {
                if let Some((name, v, _)) = pairs.iter().find(|(n, _, present)| *present && xdm::rt::same_key(k, &AtomicValue::string(n))) {
                    out.put(AtomicValue::string(name), v.clone());
                }
            }
            for (name, v, present) in pairs {
                if !present {
                    out.put(AtomicValue::string(&name), v);
                }
            }
            Ok(vec![xdm::rt::map_item(out)])
        }
        (ItemT::Record(_), _) => Err(XdmError::new("XPTY0004", "cast as a record type: the operand is not one map")),
        _ => Err(XdmError::new("XPST0080", "not a permitted target type for cast or castable")),
    }
}

/// EVAL::CAST-ATOM-TO-ALTERNATIVES: ATOM unchanged when it is an instance
/// of an alternative and is not a string or xs:untypedAtomic, which are cast
/// as from a string; otherwise cast to each alternative in turn until one
/// cast succeeds (spec:fn-40#casting-to-union “Casting to union types”), an
/// enumeration alternative taking ATOM's string when it is one of its
/// values; else FORG0001.
fn cast_atom_to_alternatives<'d>(atom: Item<'d>, target: &ItemT, ns: &xdm::rt::StaticNs<'_>, d: &crate::ctx::Dyn<'d>) -> XdmResult<Item<'d>> {
    let alts = alternatives(target);
    let from_string = match &atom {
        Item::Atomic(a @ (AtomicValue::UntypedAtomic(_) | AtomicValue::String(..))) => {
            let _ = a;
            true
        }
        Item::Atomic(a) => is_subtype(type_local(a), "string"),
        _ => false,
    };
    if !from_string && alts.iter().any(|t| t.matches_in(&atom, Some(d))) {
        return Ok(atom);
    }
    for alt in &alts {
        match alt {
            ItemT::Enum(values) => {
                let string = if ItemT::Atomic("string").matches_in(&atom, Some(d)) { Ok(vec![atom.clone()]) } else { crate::funcs::cast_expr(vec![atom.clone()], "string", false, ns) };
                if let Ok(s) = string {
                    if let [Item::Atomic(a)] = s.as_slice() {
                        if values.iter().any(|v| *v == a.string_value()) {
                            return Ok(Item::Atomic(a.clone()));
                        }
                    }
                }
            }
            ItemT::Atomic(name) => {
                if let Ok(mut v) = crate::funcs::cast_expr(vec![atom.clone()], name, false, ns) {
                    if v.len() == 1 {
                        return Ok(v.remove(0));
                    }
                }
            }
            _ => {}
        }
    }
    Err(XdmError::new("FORG0001", "cast: the value can be cast to no alternative of the target type"))
}

/// EVAL::CAST-TO-SEQUENCE-TYPE: VALUE, a member of an array or a value of a
/// map or a field being cast, cast to ST (spec:xpath-40#casting-to-sequence-type
/// “Casting to a Sequence Type”): empty-sequence() takes the empty sequence
/// alone; each item matching ST's item type is kept, each other cast to it
/// when it is a cast target (a generalized atomic, array, map or record
/// type), else XPTY0004; and the count ST's occurrence indicator admits, else
/// XPTY0004.
pub fn cast_to_sequence_type<'d>(value: Vec<Item<'d>>, st: &SeqType, ns: &xdm::rt::StaticNs<'_>, d: &crate::ctx::Dyn<'d>) -> XdmResult<Vec<Item<'d>>> {
    let Some(t) = &st.item else {
        return if value.is_empty() { Ok(value) } else { Err(XdmError::new("XPTY0004", format!("cast: a value of {} items where empty-sequence() is required", value.len()))) };
    };
    let mut out = Vec::new();
    for item in value {
        if t.matches_in(&item, Some(d)) {
            out.push(item);
            continue;
        }
        match t {
            ItemT::Atomic(name) => out.extend(crate::funcs::cast_expr(vec![item], name, false, ns)?),
            ItemT::Array(_) | ItemT::Map(_) | ItemT::Record(_) => out.extend(cast_to_item_type(vec![item], t, false, ns, d)?),
            ItemT::Choice(_) | ItemT::Enum(_) if alternatives(t).iter().all(|a| matches!(a, ItemT::Atomic(_) | ItemT::Enum(_))) => out.extend(cast_to_item_type(vec![item], t, false, ns, d)?),
            _ => return Err(XdmError::new("XPTY0004", "cast: an item that does not match the required item type, which is not a cast target")),
        }
    }
    if !st.occ.admits(out.len()) {
        return Err(XdmError::new("XPTY0004", format!("cast: {} items where the required type's occurrence indicator admits another number", out.len())));
    }
    Ok(out)
}

/// `(:single-type atomic-type :optional?)` for `cast as` / `castable as`:
/// the target and whether `?` was written. xs:NOTATION and
/// xs:anyAtomicType are XPST0080 (XPath 3.1 §3.14.2).
pub fn single_type(ir: &Ir, sc: &StaticContext) -> Result<(&'static str, bool), CompileError> {
    let n = node(ir)?;
    if n.name() != "single-type" {
        return Err(CompileError::not_yet("missing head", format!("{} as a single type", n.name())));
    }
    let t = node(n.args.first().ok_or_else(|| CompileError::not_yet("missing head", "empty single-type"))?)?;
    if t.name() != "atomic-type" {
        return Err(CompileError::not_yet("missing head", format!("cast to {}", t.name())));
    }
    // the three built-in list types are cast targets too (XPath 3.1
    // §3.14.2), though no item type
    let local = t.args.last().and_then(plain).unwrap_or("");
    let prefix_is_xs = match t.resolved() {
        Some(r) => r == Ok(XS_NS),
        None => t.args.len() > 1 && t.args.first().and_then(plain).and_then(|p| sc.namespace(p)) == Some(XS_NS),
    };
    if prefix_is_xs {
        if let Some(list) = crate::funcs::LIST_TYPES.iter().find(|(l, _)| *l == local) {
            let optional = n.args.get(1).and_then(Ir::node).is_some_and(|o| o.name() == "optional");
            return Ok((list.0, optional));
        }
    }
    // xs:anySimpleType is no atomic type, and a cast target XPST0080 names
    if prefix_is_xs && local == "anySimpleType" {
        return Err(CompileError::Static(XdmError::new("XPST0080", "cannot cast to xs:anySimpleType")));
    }
    let name = match atomic_type_name(t, sc) {
        // XQuery 3.1 §3.18.2: `If the target type of a cast expression is
        // not ... an atomic type that is in the in-scope schema types ...
        // a static error is raised [err:XQST0052]'
        Err(CompileError::Static(e)) if sc.xquery && e.code == "XPST0051" => return Err(CompileError::Static(XdmError::new("XQST0052", e.message))),
        r => r?,
    };
    if matches!(name, "NOTATION" | "anyAtomicType") {
        return Err(CompileError::Static(XdmError::new("XPST0080", format!("cannot cast to xs:{name}"))));
    }
    let optional = n.args.get(1).and_then(Ir::node).is_some_and(|o| o.name() == "optional");
    Ok((name, optional))
}

/// `treat as`: the value itself when it matches, XPDY0050 otherwise.
pub fn treat<'d>(seq: Vec<Item<'d>>, t: &SeqType, d: &crate::ctx::Dyn<'d>) -> XdmResult<Vec<Item<'d>>> {
    if t.matches_in(&seq, Some(d)) {
        Ok(seq)
    } else {
        Err(XdmError::new("XPDY0050", "treat as: the value does not match the required type"))
    }
}

/// ARGS without a trailing `:annotations LIST` (plan-0030 F1: an inline
/// function's or a function test's annotations, written last).
pub fn strip_annotations(args: &[Ir]) -> &[Ir] {
    match args {
        [rest @ .., k, Ir::List(_)] if k.node().is_some_and(|k| k.name() == "annotations" && k.args.is_empty()) => rest,
        all => all,
    }
}

/// What a function test's ARGS admit by the trailing `:updating-admits
/// MODE' the reader writes while the XQuery Update Facility is on (cl
/// plan-0573; XQUF 3.0 §2.3.2), none without one (a test with no mark
/// admits both, decision 730) — read into the item type since cl plan-0603.
pub fn updating_admits(args: &[Ir]) -> Option<Admits> {
    match args {
        [.., k, m] if k.node().is_some_and(|k| k.name() == "updating-admits" && k.args.is_empty()) => match m.node().map(|m| m.name()) {
            Some("simple") => Some(Admits::Simple),
            Some("updating") => Some(Admits::Updating),
            Some("both") => Some(Admits::Both),
            _ => None,
        },
        _ => None,
    }
}

/// A function test's ARGS without the `:updating-admits MODE' the reader
/// writes while the XQuery Update Facility is on (cl plan-0573; XQUF 3.0
/// §2.3.2), which [`updating_admits`] reads.
pub fn strip_updating_admits(args: &[Ir]) -> &[Ir] {
    match args {
        [rest @ .., k, _] if k.node().is_some_and(|k| k.name() == "updating-admits" && k.args.is_empty()) => rest,
        all => all,
    }
}

/// The (URI, local) names of the annotations ARGS end with (an inline
/// function's `:annotations ((PAIR VALUE …) …)'), none when it has none
/// (cl plan-0573: its %updating and %simple, XQUF 3.0 §7.9).
pub fn annotation_names(args: &[Ir]) -> Vec<(String, String)> {
    let [.., k, Ir::List(anns)] = args else { return Vec::new() };
    if !k.node().is_some_and(|k| k.name() == "annotations" && k.args.is_empty()) {
        return Vec::new();
    }
    let text = |x: &Ir| match x {
        Ir::Atom(crate::ir::Atom::Str(s)) => Some(s.clone()),
        Ir::Node(n) if n.name() == "literal" => match n.args.first() {
            Some(Ir::Atom(crate::ir::Atom::Str(s))) => Some(s.clone()),
            _ => None,
        },
        _ => None,
    };
    anns.iter()
        .filter_map(|a| match a {
            Ir::List(parts) => parts.first().and_then(Ir::node).filter(|p| p.name() == "pair" && p.args.len() == 2).and_then(|p| Some((text(&p.args[0])?, text(&p.args[1])?))),
            _ => None,
        })
        .collect()
}

/// Whether S is an NCName.
pub fn is_ncname_text(s: &str) -> bool {
    xdm::rt::is_ncname(s)
}
