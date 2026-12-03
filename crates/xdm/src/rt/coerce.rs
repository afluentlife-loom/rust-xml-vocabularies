//! The coercion of one atomic value (plan-0134 S2): XPath 3.1's function
//! conversion rules and XPath 4.0's coercion rules for an atomic expected
//! type — an untypedAtomic cast, numeric and URI promotion, 4.0's
//! relabeling and Implicit Casting — and the casts they rest on. ONE
//! implementation for both tiers: the interpreter's call door
//! (xpath_ir::funcs::convert) and the compiled tier's kernel entries
//! ([`super::conv`]) both call [`coerce_atomic`]; until plan-0134 it was
//! the interpreter's alone (xpath-ir's funcs.rs), and the compiled tier's
//! entries converted nothing.

use super::{cast, cast_qname, number, AsItem, Item, Seq, StaticNs};
use crate::duration::DurKind;
use crate::gregorian::GKind;
use crate::value::{AtomicValue, Decimal, IntType, StrType};
use crate::{XdmError, XdmResult};
use xdm_generated::atomic_types::{atomic_type, is_subtype};
use xdm_generated::cast_matrix::{is_cast_allowed, CastFamily, FAMILY_BY_TYPE_NAME};

/// xpath_ir::plan::NOT_YET: the code of an error the judge reads as not yet.
const NOT_YET: &str = "NOTYET";

/// The statically known namespaces a cast to xs:QName reads where the
/// caller names none: the predeclared prefixes (xpath_ir::funcs::STATIC_NS,
/// whose URIs these are).
pub const KERNEL_NS: StaticNs<'static> = StaticNs {
    bindings: &[
        ("fn", "http://www.w3.org/2005/xpath-functions"),
        ("xs", "http://www.w3.org/2001/XMLSchema"),
        ("map", "http://www.w3.org/2005/xpath-functions/map"),
        ("array", "http://www.w3.org/2005/xpath-functions/array"),
        ("math", "http://www.w3.org/2005/xpath-functions/math"),
        ("err", "http://www.w3.org/2005/xqt-errors"),
    ],
    default_element: None,
};

/// An atomic value's type, by its xs: local name.
pub fn type_local(a: &AtomicValue) -> &'static str {
    a.type_name().strip_prefix("xs:").unwrap_or("anyAtomicType")
}

pub fn is_numeric_type(local: &str) -> bool {
    ["double", "float", "decimal"].iter().any(|t| is_subtype(local, t))
}

/// A relabeled as an instance of the derived type T, or None when the rule
/// does not apply (xpath-40@2026-10-28#id-item-coercion-rules: `If R is
/// derived from some primitive atomic type P, then J is relabeled as an
/// instance of R if … J is an instance of P. J is not an instance of R.
/// The datum of J is within the value space of R'). The value space is
/// asked as the cast to T keeping A's datum: `Relabeling is not the same
/// as casting' — the cast truncates 2.5 to 2, collapses ' a' to `a' and
/// drops P1Y's months, and each changes the datum, so none is relabeled.
/// The caller has found A no instance of T, and asks under 4.0 only (cl's
/// RELABEL-ATOMIC; plan-0121 S1). xs:dateTimeStamp has no value of its own
/// here (a cast keeps the xs:dateTime annotation), so it is not relabeled
/// to: NOT YET.
pub fn relabel(a: &AtomicValue, t: &str) -> Option<AtomicValue> {
    let p = atomic_type(t)?.primitive?;
    if p == t || t == "dateTimeStamp" || !is_subtype(type_local(a), p) {
        return None;
    }
    // xs:integer and the types derived from it: the datum an integer (an
    // xs:decimal's only when it is whole), the value space IntType's
    // facets — asked without a cast, as a field call's hot path asks it
    if p == "decimal" {
        let i = match a {
            AtomicValue::Integer(i) | AtomicValue::DerivedInteger(i, _) => i.clone(),
            AtomicValue::Decimal(d) => match d.clone().normalized() {
                Decimal { unscaled, scale: 0 } => unscaled,
                _ => return None,
            },
            _ => return None,
        };
        return match IntType::from_local(t) {
            Some(it) => it.admits(&i).then_some(AtomicValue::DerivedInteger(i, it)),
            None => (t == "integer").then_some(AtomicValue::Integer(i)),
        };
    }
    let r = cast_atomic(a.clone(), t).ok()?;
    let same = match (a, &r) {
        (AtomicValue::Duration(x), AtomicValue::Duration(y)) => x.months == y.months && x.nanos == y.nanos,
        _ => a.string_value() == r.string_value(),
    };
    same.then_some(r)
}

/// XPath 4.0's Implicit Casting table, (from, to), less 3.1's promotions.
const IMPLICIT_CASTS_40: &[(&str, &str)] = &[("double", "decimal"), ("float", "decimal"), ("double", "float"), ("string", "anyURI"), ("hexBinary", "base64Binary"), ("base64Binary", "hexBinary")];

/// One atomic value to the parameter type T (an xs: local name, or the
/// pseudo-type `numeric`).
pub fn coerce_atomic(a: AtomicValue, t: &str, xp40: bool) -> XdmResult<AtomicValue> {
    if let AtomicValue::UntypedAtomic(u) = &a {
        return match t {
            "anyAtomicType" => Ok(a),
            // XPath 3.1 §3.1.5.2: `If the item is of type xs:untypedAtomic
            // and the expected type is namespace-sensitive, a type error
            // [err:XPTY0117] is raised'
            "QName" | "NOTATION" => Err(XdmError::new("XPTY0117", format!("xs:untypedAtomic where the namespace-sensitive xs:{t} is required"))),
            "numeric" | "double" => cast_atomic(AtomicValue::UntypedAtomic(u.clone()), "double"),
            other => cast_atomic(AtomicValue::UntypedAtomic(u.clone()), other),
        };
    }
    let have = type_local(&a);
    if t == "anyAtomicType" || is_subtype(have, t) || (t == "numeric" && is_numeric_type(have)) {
        return Ok(a);
    }
    // XPath 4.0's relabeling (relabel), 4.0 only: 3.1 refuses a derived
    // type's value given as its base's (plan-0121 S1, cl's RELABEL-ATOMIC)
    if xp40 {
        if let Some(r) = relabel(&a, t) {
            return Ok(r);
        }
    }
    // numeric promotion (XPath 3.1 §B.1): to double from any number, to
    // float from a decimal or an integer
    if t == "double" && is_numeric_type(have) {
        return Ok(AtomicValue::Double(number(&a)));
    }
    if t == "float" && is_subtype(have, "decimal") {
        return Ok(AtomicValue::Float(number(&a) as f32));
    }
    // URI promotion (XPath 3.1 §B.1)
    if t == "string" && have == "anyURI" {
        return Ok(AtomicValue::string(&a.string_value()));
    }
    // XPath 4.0's Implicit Casting (spec:xpath-40#id-item-coercion-rules “Item Coercion Rules”: `If there
    // is an entry (from, to) in the following table such that J is an
    // instance of from, and to is R, then J is cast to type R'), less the
    // entries 3.1's promotions above already make; cl's
    // CK:+IMPLICIT-CASTS-40+ (cl plan-0090 S4), 4.0 only
    if xp40 && IMPLICIT_CASTS_40.iter().any(|(from, to)| *to == t && is_subtype(have, from)) {
        return cast_atomic(a, t);
    }
    Err(XdmError::new("XPTY0004", format!("{} where {t} is required", a.type_name())))
}

/// The kernel's cast targets.
pub fn as_item(t: &str) -> Option<AsItem> {
    Some(match t {
        "string" => AsItem::Str,
        "boolean" => AsItem::Boolean,
        "integer" => AsItem::Integer,
        "decimal" => AsItem::Decimal,
        "double" => AsItem::Double,
        "date" => AsItem::Date,
        "time" => AsItem::Time,
        "dateTime" => AsItem::DateTime,
        "untypedAtomic" => AsItem::UntypedAtomic,
        "normalizedString" => AsItem::Derived(StrType::NormalizedString),
        "token" => AsItem::Derived(StrType::Token),
        "language" => AsItem::Derived(StrType::Language),
        "NMTOKEN" => AsItem::Derived(StrType::NmToken),
        "Name" => AsItem::Derived(StrType::Name),
        "NCName" => AsItem::Derived(StrType::NcName),
        "ID" => AsItem::Derived(StrType::Id),
        "IDREF" => AsItem::Derived(StrType::IdRef),
        "ENTITY" => AsItem::Derived(StrType::Entity),
        "duration" => AsItem::Duration(DurKind::Duration),
        "dayTimeDuration" => AsItem::Duration(DurKind::DayTime),
        "yearMonthDuration" => AsItem::Duration(DurKind::YearMonth),
        "float" => AsItem::Float,
        "anyURI" => AsItem::AnyUri,
        "hexBinary" => AsItem::HexBinary,
        "base64Binary" => AsItem::Base64Binary,
        "gYear" => AsItem::G(GKind::Year),
        "gYearMonth" => AsItem::G(GKind::YearMonth),
        "gMonth" => AsItem::G(GKind::Month),
        "gMonthDay" => AsItem::G(GKind::MonthDay),
        "gDay" => AsItem::G(GKind::Day),
        _ => return None,
    })
}

/// The cast family a value is cast FROM: its primitive type's.
fn source_family(a: &AtomicValue) -> CastFamily {
    let primitive = atomic_type(type_local(a)).and_then(|t| t.primitive).unwrap_or("string");
    match primitive {
        "string" | "untypedAtomic" => CastFamily::String,
        "decimal" | "double" | "float" => CastFamily::Numeric,
        "duration" => CastFamily::Duration,
        "boolean" => CastFamily::Boolean,
        "date" => CastFamily::Date,
        "dateTime" => CastFamily::DateTime,
        "time" => CastFamily::Time,
        "gDay" => CastFamily::GDay,
        "gMonth" => CastFamily::GMonth,
        "gMonthDay" => CastFamily::GMonthDay,
        "gYear" => CastFamily::GYear,
        "gYearMonth" => CastFamily::GYearMonth,
        "hexBinary" => CastFamily::HexBinary,
        "base64Binary" => CastFamily::Base64Binary,
        "anyURI" => CastFamily::AnyUri,
        "QName" => CastFamily::Qname,
        _ => CastFamily::Other,
    }
}

/// One atomic value cast to T (F&O 3.1 §19). A pair the casting table
/// (xdm-generated's CAST_ALLOWED) does not admit is XPTY0004.
pub fn cast_atomic(a: AtomicValue, t: &str) -> XdmResult<AtomicValue> {
    cast_atomic_ns(a, t, &KERNEL_NS)
}

/// [`cast_atomic`] in the statically known namespaces NS (a cast to
/// xs:QName reads its prefix there).
pub fn cast_atomic_ns(a: AtomicValue, t: &str, ns: &StaticNs<'_>) -> XdmResult<AtomicValue> {
    // to the union xs:numeric: a number stays itself, anything else is cast
    // to its first member type, xs:double
    if t == "numeric" {
        return if is_numeric_type(type_local(&a)) { Ok(a) } else { cast_atomic(a, "double") };
    }
    // xs:dateTimeStamp (XSD 1.1 Part 2 §3.4.28): an xs:dateTime whose
    // timezone is required, FORG0001 without one. The value keeps the
    // kernel's xs:dateTime annotation: the kernel has no dateTimeStamp
    // value of its own
    if t == "dateTimeStamp" {
        let v = cast_atomic_ns(a, "dateTime", ns)?;
        return match &v {
            AtomicValue::DateTime(d) if d.tz.is_some() => Ok(v),
            _ => Err(XdmError::new("FORG0001", format!("{} has no timezone, which xs:dateTimeStamp requires", Item::Atomic(v.clone()).string_value()?))),
        };
    }
    // xs:error has no value to cast to (XSD 1.1 Part 1 §3.16.7.3)
    if t == "error" {
        return Err(XdmError::new("FORG0001", format!("{} cannot be cast to xs:error, which has no values", a.type_name())));
    }
    if let Some((_, to)) = FAMILY_BY_TYPE_NAME.iter().find(|(n, _)| *n == t) {
        if !is_cast_allowed(source_family(&a), *to) {
            return Err(XdmError::new("XPTY0004", format!("{} cannot be cast to xs:{t}", a.type_name())));
        }
    }
    if t == "QName" {
        return match cast_qname(&[Item::Atomic(a)], ns)?.pop() {
            Some(Item::Atomic(q)) => Ok(q),
            _ => Err(XdmError::new("XPTY0004", "a cast to xs:QName produced no value")),
        };
    }
    let a = a.primitive();
    if let Some(it) = IntType::from_local(t) {
        let AtomicValue::Integer(i) = cast_atomic(a, "integer")? else { unreachable!("an integer cast") };
        if !it.admits(&i) {
            return Err(XdmError::new("FORG0001", format!("{i} is outside the value space of xs:{t}")));
        }
        return Ok(AtomicValue::DerivedInteger(i, it));
    }
    let target = as_item(t).ok_or_else(|| XdmError::new(NOT_YET, format!("type rule: cast to xs:{t}")))?;
    match cast(vec![Item::Atomic(a)], target)?.pop() {
        Some(Item::Atomic(v)) => Ok(v),
        _ => Err(XdmError::new("XPTY0004", "a cast produced no value")),
    }
}

// ---- a sequence against a declared type (plan-0134 S2) -----------------

use std::borrow::Cow;
use xdm_generated::function_table::{FunctionSignature, ItemType, NodeKindTest, Occurrence, SequenceType, FUNCTION_SIGNATURES};

/// One parameter's declared type as the call door converts by it: a
/// SequenceType an ItemType renders, or a CHOICE of item types (XPath 4.0
/// spec:xpath-40#id-item-coercion-rules “Item Coercion Rules”), read alternative by alternative. (Until cl plan-0234 also a type
/// left unchecked, a JNode's, which only plan-0134's carried rows used.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Param {
    Seq(SequenceType),
    Choice(&'static [ItemType], Occurrence),
}

/// Does OCC admit N items?
pub fn occurrence_admits(occ: Occurrence, n: usize) -> bool {
    match occ {
        Occurrence::One => n == 1,
        Occurrence::Optional => n <= 1,
        Occurrence::ZeroOrMore => true,
        Occurrence::OneOrMore => n >= 1,
    }
}

fn occ_char(o: Occurrence) -> &'static str {
    match o {
        Occurrence::One => "",
        Occurrence::Optional => "?",
        Occurrence::ZeroOrMore => "*",
        Occurrence::OneOrMore => "+",
    }
}

/// Is A an instance of the atomic type T (an xs: local name, or the union
/// `numeric')? The common types by their value's variant, the rest by the
/// generated type hierarchy.
pub fn atomic_instance(a: &AtomicValue, t: &str) -> bool {
    match (t, a) {
        ("anyAtomicType", _) => true,
        ("string", AtomicValue::String(..))
        | ("double", AtomicValue::Double(_))
        | ("float", AtomicValue::Float(_))
        | ("boolean", AtomicValue::Boolean(_))
        | ("integer", AtomicValue::Integer(_) | AtomicValue::DerivedInteger(..))
        | ("decimal", AtomicValue::Decimal(_) | AtomicValue::Integer(_) | AtomicValue::DerivedInteger(..))
        | ("numeric", AtomicValue::Integer(_) | AtomicValue::DerivedInteger(..) | AtomicValue::Decimal(_) | AtomicValue::Float(_) | AtomicValue::Double(_))
        | ("untypedAtomic", AtomicValue::UntypedAtomic(_)) => true,
        ("numeric", _) => false,
        (_, AtomicValue::UntypedAtomic(_)) => false,
        _ => is_subtype(type_local(a), t),
    }
}

/// Does the item I match the item type T as far as the kernel can tell: a
/// typed map, array or function type by its kind (the caller judges the
/// rest).
pub fn item_matches(t: &ItemType, i: &Item<'_>) -> bool {
    match (t, i) {
        (ItemType::AnyItem, _) => true,
        (ItemType::EmptySequence, _) => false,
        (ItemType::Atomic(t), Item::Atomic(a)) => atomic_instance(a, t),
        (ItemType::Node(None), Item::Node(_)) => true,
        (ItemType::Node(Some(k)), Item::Node(n)) => node_kind_is(*k, n),
        (ItemType::NamedNode { kind, namespace_uri, local_name }, Item::Node(n)) => {
            node_kind_is(*kind, n) && n.name().is_some_and(|q| q.namespace.as_deref().unwrap_or("") == *namespace_uri && &*q.local == *local_name)
        }
        (ItemType::MapWildcard | ItemType::MapTyped { .. }, Item::Map(_)) => true,
        (ItemType::ArrayWildcard | ItemType::ArrayTyped { .. }, Item::Array(_)) => true,
        (ItemType::FunctionWildcard | ItemType::FunctionTyped { .. }, Item::Function(_) | Item::Map(_) | Item::Array(_)) => true,
        // emitter 5's members (cl plan-0149; cl plan-0219): 4.0's node() a
        // GNode, and this port's nodes XNodes; a labeled record the door
        // meets as a record, field by field (super::records, cl plan-0234,
        // David's decision 350; until then a map by its kind), one the port
        // does not carry and a map keyed by a choice or an enumeration, maps
        // by their kind (the keys are the caller's, as a typed map's are);
        // an enumeration, an xs:string equal to one of its values
        // (codepoints); a choice, any alternative. A JNode type matches
        // nothing here (the port has no JNode), nor does `none'.
        (ItemType::GNode, Item::Node(_)) => true,
        (ItemType::NamedRecord { namespace_uri, local_name }, Item::Map(m)) => match super::records::record_fields(namespace_uri, local_name) {
            Some(fields) => super::records::map_matches_record(m, fields),
            None => true,
        },
        (ItemType::MapKeyed { .. }, Item::Map(_)) => true,
        (ItemType::Enum(values), Item::Atomic(a)) => enum_member(a, values),
        (ItemType::Choice(alts), i) => alts.iter().any(|t| item_matches(t, i)),
        _ => false,
    }
}

/// Is A an xs:string (or a subtype) whose value is one of VALUES?
fn enum_member(a: &AtomicValue, values: &[&str]) -> bool {
    atomic_instance(a, "string") && Item::Atomic(a.clone()).string_value().is_ok_and(|s| values.contains(&s.as_str()))
}

/// A converted to an enumeration of VALUES (spec:xpath-40#id-coercion-rules “Coercion Rules”: an
/// enumeration is a subtype of xs:string): A coerced to xs:string, then
/// one of the values or XPTY0004.
fn coerce_enum(a: AtomicValue, values: &[&str], xp40: bool) -> XdmResult<AtomicValue> {
    let s = coerce_atomic(a, "string", xp40)?;
    if enum_member(&s, values) {
        Ok(s)
    } else {
        Err(XdmError::new("XPTY0004", format!("{:?} is not one of the enumeration's values {values:?}", Item::Atomic(s).string_value().unwrap_or_default())))
    }
}

fn node_kind_is(k: NodeKindTest, n: &crate::tree::NodeRef<'_>) -> bool {
    use crate::tree::NodeKind;
    matches!(
        (k, n.kind()),
        (NodeKindTest::Document, NodeKind::Document)
            | (NodeKindTest::Element, NodeKind::Element)
            | (NodeKindTest::Attribute, NodeKind::Attribute)
            | (NodeKindTest::Text, NodeKind::Text)
            | (NodeKindTest::Comment, NodeKind::Comment)
            | (NodeKindTest::ProcessingInstruction, NodeKind::ProcessingInstruction)
    )
}

fn what(i: &Item<'_>) -> String {
    match i {
        Item::Atomic(a) => a.type_name().to_string(),
        Item::Node(_) => "a node".into(),
        Item::Function(_) => "a function item".into(),
        Item::Map(_) => "a map".into(),
        Item::Array(_) => "an array".into(),
    }
}

/// Atomization (XPath 3.1 §2.4.2) of a whole sequence, an array to its
/// members' atomized values.
pub fn atomize_seq<'d>(seq: Seq<'d>) -> XdmResult<Seq<'d>> {
    if seq.iter().all(|i| matches!(i, Item::Atomic(_))) {
        return Ok(seq);
    }
    let mut out = Vec::with_capacity(seq.len());
    for i in &seq {
        match i {
            Item::Array(_) => {
                let mut flat = Vec::new();
                super::flatten_into(std::slice::from_ref(i), &mut flat);
                out.extend(atomize_seq(flat)?);
            }
            other => out.push(Item::Atomic(other.atomize()?)),
        }
    }
    Ok(out)
}

/// Is SEQ already of EXPECTED, so that converting it is the identity? An
/// atomic type's items each an instance of it, a node test's, map's,
/// array's, function's of its kind, and the cardinality — the run-time
/// half of the identity elision (plan-0134 H3): the caller hands SEQ on as
/// it is, not rebuilt.
pub fn is_identity(seq: &[Item<'_>], expected: &SequenceType) -> bool {
    occurrence_admits(expected.occurrence, seq.len())
        && match &expected.item {
            ItemType::AnyItem => true,
            ItemType::EmptySequence => seq.is_empty(),
            t => seq.iter().all(|i| item_matches(t, i)) && !matches!(t, ItemType::MapTyped { .. } | ItemType::MapKeyed { .. } | ItemType::ArrayTyped { .. } | ItemType::FunctionTyped { .. }),
        }
}

/// SEQ converted to EXPECTED by the function conversion rules (XPath 3.1
/// §3.1.5.2) or the coercion rules (spec:xpath-40#id-coercion-rules “Coercion Rules”, XP40), as the kernel
/// judges an item: an atomic type's atomization, [`coerce_atomic`] per
/// item, then the cardinality; a node test's, a map's, an array's, a
/// function's kind and the cardinality; XPTY0004 for argument POSITION
/// (from 0) when either fails. A typed map, array or function type's
/// further match — its function coercion — is the caller's: the
/// interpreter's door has the signatures of its closures, and no compiled
/// entry declares one.
pub fn coerce_seq<'d>(seq: Seq<'d>, expected: &SequenceType, position: usize, xp40: bool) -> XdmResult<Seq<'d>> {
    if is_identity(&seq, expected) {
        return Ok(seq);
    }
    let bad = |what: String| XdmError::new("XPTY0004", format!("argument {}: {what}", position + 1));
    match &expected.item {
        ItemType::Atomic(t) => {
            let atoms = atomize_seq(seq)?;
            if !occurrence_admits(expected.occurrence, atoms.len()) {
                return Err(bad(format!("{} item(s) where the parameter is {t}{}", atoms.len(), occ_char(expected.occurrence))));
            }
            let mut out = Vec::with_capacity(atoms.len());
            for i in atoms {
                let Item::Atomic(a) = i else { unreachable!("atomized") };
                out.push(Item::Atomic(coerce_atomic(a, t, xp40).map_err(|e| if e.code == "XPTY0004" { bad(e.message) } else { e })?));
            }
            Ok(out)
        }
        ItemType::AnyItem if occurrence_admits(expected.occurrence, seq.len()) => Ok(seq),
        ItemType::AnyItem => Err(bad(format!("{} item(s) do not match the parameter's occurrence", seq.len()))),
        ItemType::EmptySequence if seq.is_empty() => Ok(seq),
        ItemType::EmptySequence => Err(bad("expected the empty sequence".into())),
        ItemType::Choice(alts) => coerce_choice(seq, alts, expected.occurrence, position, xp40),
        ItemType::Enum(values) => {
            let atoms = atomize_seq(seq)?;
            if !occurrence_admits(expected.occurrence, atoms.len()) {
                return Err(bad(format!("{} item(s) where the parameter is an enumeration{}", atoms.len(), occ_char(expected.occurrence))));
            }
            let mut out = Vec::with_capacity(atoms.len());
            for i in atoms {
                let Item::Atomic(a) = i else { unreachable!("atomized") };
                out.push(Item::Atomic(coerce_enum(a, values, xp40).map_err(|e| if e.code == "XPTY0004" { bad(e.message) } else { e })?));
            }
            Ok(out)
        }
        t => {
            if let Some(i) = seq.iter().find(|i| !item_matches(t, i)) {
                let want = match t {
                    ItemType::Node(_) | ItemType::NamedNode { .. } | ItemType::GNode => "a node",
                    ItemType::MapWildcard | ItemType::MapTyped { .. } | ItemType::MapKeyed { .. } | ItemType::NamedRecord { .. } => "a map",
                    ItemType::JNode { .. } => "a JNode",
                    ItemType::NoneType => "no value (none)",
                    ItemType::ArrayWildcard | ItemType::ArrayTyped { .. } => "an array",
                    _ => "a function item",
                };
                return Err(bad(format!("{} where {want} is required", what(i))));
            }
            if !occurrence_admits(expected.occurrence, seq.len()) {
                return Err(bad(format!("{} item(s) do not match the parameter's occurrence", seq.len())));
            }
            Ok(seq)
        }
    }
}

/// SEQ converted to a CHOICE of item types and OCC (spec:xpath-40#id-item-coercion-rules “Item Coercion Rules”): each
/// item that matches an alternative is kept as it is (`coerced to the
/// first alternative in R that J matches'); any other is coerced to each
/// alternative in order until one does not raise a type error — an atomic
/// alternative by atomizing it and [`coerce_atomic`], any other by
/// matching — and if every one fails, the error is the FIRST attempt's
/// (`The error code used in the event of failure should be the error code
/// arising from the first unsuccessful matching attempt'); then the
/// cardinality.
pub fn coerce_choice<'d>(seq: Seq<'d>, alts: &[ItemType], occ: Occurrence, position: usize, xp40: bool) -> XdmResult<Seq<'d>> {
    let bad = |what: String| XdmError::new("XPTY0004", format!("argument {}: {what}", position + 1));
    let mut out = Vec::with_capacity(seq.len());
    for j in seq {
        if alts.iter().any(|t| item_matches(t, &j)) {
            out.push(j);
            continue;
        }
        let mut first: Option<XdmError> = None;
        let mut done = None;
        for t in alts {
            let attempt = match t {
                ItemType::Atomic(name) => atomize_seq(vec![j.clone()]).and_then(|atoms| {
                    atoms
                        .into_iter()
                        .map(|a| match a {
                            Item::Atomic(a) => coerce_atomic(a, name, xp40).map(Item::Atomic).map_err(|e| if e.code == "XPTY0004" { bad(e.message) } else { e }),
                            _ => unreachable!("atomized"),
                        })
                        .collect::<XdmResult<Vec<_>>>()
                }),
                ItemType::Enum(values) => atomize_seq(vec![j.clone()]).and_then(|atoms| {
                    atoms
                        .into_iter()
                        .map(|a| match a {
                            Item::Atomic(a) => coerce_enum(a, values, xp40).map(Item::Atomic).map_err(|e| if e.code == "XPTY0004" { bad(e.message) } else { e }),
                            _ => unreachable!("atomized"),
                        })
                        .collect::<XdmResult<Vec<_>>>()
                }),
                other => Err(bad(format!("{} matches no alternative of the choice ({other:?} the first tried)", what(&j)))),
            };
            match attempt {
                Ok(v) => {
                    done = Some(v);
                    break;
                }
                Err(e) => {
                    first.get_or_insert(e);
                }
            }
        }
        match done {
            Some(v) => out.extend(v),
            None => return Err(first.unwrap_or_else(|| bad("a choice of no alternatives".into()))),
        }
    }
    if !occurrence_admits(occ, out.len()) {
        return Err(bad(format!("{} item(s) do not match the parameter's occurrence", out.len())));
    }
    Ok(out)
}

// ---- the compiled tier's entries (plan-0134 S2) ------------------------

/// F&O 3.1's declared signature for KEY (`fn:abs#1'): the export's index
/// (FUNCTION_SIGNATURES), which since cl's emitter 5 carries fn:error's rows
/// too (until cl plan-0234 they were read from plan-0134's carried rows,
/// CARRIED_31). A kernel entry the compiled tier calls asks it once.
pub fn signature_31(key: &str) -> &'static FunctionSignature {
    FUNCTION_SIGNATURES
        .binary_search_by(|(k, _)| k.cmp(&key))
        .ok()
        .map(|i| &FUNCTION_SIGNATURES[i].1)
        .unwrap_or_else(|| panic!("{key}: no F&O 3.1 signature"))
}

/// The declared signature of a kernel entry, looked up once.
#[macro_export]
macro_rules! entry_signature {
    ($key:literal) => {{
        static S: std::sync::OnceLock<&'static xdm_generated::function_table::FunctionSignature> = std::sync::OnceLock::new();
        *S.get_or_init(|| $crate::rt::coerce::signature_31($key))
    }};
}

/// Argument POSITION of a kernel entry converted by its declared SIG (F&O
/// 3.1: the compiled tier compiles XSLT 3.0): borrowed as it is when the
/// conversion is the identity, which it is for every value the
/// interpreter's door has already converted; else [`coerce_seq`]. Under
/// XPath 1.0 compatibility mode (COMPAT) the 1.0 rules first (XPath 3.1
/// §3.1.5.2: V[1], then fn:string for xs:string, fn:number for xs:double),
/// as the interpreter's Expr::Compat10.
pub fn entry_arg<'a, 'd>(sig: &FunctionSignature, position: usize, seq: &'a [Item<'d>], compat: bool) -> XdmResult<Cow<'a, [Item<'d>]>> {
    let Some(expected) = sig.params.get(position) else { return Ok(Cow::Borrowed(seq)) };
    if compat && matches!(expected.occurrence, Occurrence::One | Occurrence::Optional) && !is_identity(seq, expected) {
        let first: Seq<'d> = seq.iter().take(1).cloned().collect();
        let first = match expected.item {
            ItemType::Atomic("string") => super::fn_string_body(&first)?,
            ItemType::Atomic("double" | "numeric") => super::fn_number_body(&first, false)?,
            _ => first,
        };
        return coerce_seq(first, expected, position, false).map(Cow::Owned);
    }
    if is_identity(seq, expected) {
        return Ok(Cow::Borrowed(seq));
    }
    coerce_seq(seq.to_vec(), expected, position, false).map(Cow::Owned)
}

/// [`entry_arg`] for an optional argument.
pub fn entry_opt<'a, 'd>(sig: &FunctionSignature, position: usize, seq: Option<&'a [Item<'d>]>, compat: bool) -> XdmResult<Option<Cow<'a, [Item<'d>]>>> {
    seq.map(|s| entry_arg(sig, position, s, compat)).transpose()
}
