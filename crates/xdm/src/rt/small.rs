//! The small functions of the Rust tier's step 39 — F&O 3.1's accessors,
//! numeric, sequence, aggregate and string functions a compiled stylesheet
//! calls most, each arbitrated against the engine and SaxonJ-HE 13.0
//! (probe scratchpad/p41). A child module of `rt`, so the printer names
//! them `rt::fn_…` and they share rt's private helpers.

use super::*;
use crate::rt::coerce;

/// The one item an `xs:…?` argument names, or None for the empty sequence;
/// more than one is XPTY0004.
fn zero_or_one<'a, 'd>(seq: &'a [Item<'d>], what: &str) -> XdmResult<Option<&'a Item<'d>>> {
    match seq {
        [] => Ok(None),
        [one] => Ok(Some(one)),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: a sequence of more than one item"))),
    }
}

/// A `node()?` argument.
fn node_arg<'d>(seq: &[Item<'d>], what: &str) -> XdmResult<Option<NodeRef<'d>>> {
    match zero_or_one(seq, what)? {
        None => Ok(None),
        Some(Item::Node(n)) => Ok(Some(*n)),
        Some(Item::Atomic(a)) => Err(XdmError::new("XPTY0004", format!("{what}: an {} is not a node", a.type_name()))),
        Some(Item::Function(_) | Item::Map(_) | Item::Array(_)) => Err(XdmError::new("XPTY0004", format!("{what}: a function item is not a node"))),
    }
}

/// An `xs:integer` argument (function conversion: an untypedAtomic is cast).
///
/// An integer past i64 is read as i64's extreme on its side: every caller
/// (a position, a codepoint, a rounding precision) answers it as it
/// answers that extreme.
fn integer_arg(seq: &[Item<'_>], what: &str) -> XdmResult<i64> {
    match seq {
        [one] => match one.atomize()? {
            AtomicValue::Integer(i) => Ok(i.to_i64().unwrap_or(if i.is_negative() { i64::MIN } else { i64::MAX })),
            AtomicValue::UntypedAtomic(s) => s
                .trim()
                .parse::<i64>()
                .map_err(|_| XdmError::new("FORG0001", format!("{what}: `{s}` is not an xs:integer"))),
            a => Err(XdmError::new("XPTY0004", format!("{what}: an {} is not an xs:integer", a.type_name()))),
        },
        _ => Err(XdmError::new("XPTY0004", format!("{what}: exactly one xs:integer is required"))),
    }
}

// ---- accessors ----------------------------------------------------------

/// fn:namespace-uri (F&O 3.1): the node's namespace URI, "" for none
/// or for the empty sequence. An xs:string here — the kernel has no
/// xs:anyURI (the engine's value is one; `instance of xs:anyURI` is a door).
pub fn fn_namespace_uri<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:namespace-uri#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_namespace_uri_body(&seq)
}

/// [`fn_namespace_uri`]'s body: its arguments converted — the compiled tier's by [`fn_namespace_uri`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_namespace_uri_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let n = node_arg(seq, "fn:namespace-uri")?;
    Ok(string(n.and_then(|n| n.name().and_then(|q| q.namespace.as_deref().map(str::to_string))).as_deref().unwrap_or("")))
}

/// fn:node-name (F&O 3.1): the QName of an element, attribute or
/// processing instruction, its prefix kept; empty for any other node.
pub fn fn_node_name<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:node-name#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_node_name_body(&seq)
}

/// [`fn_node_name`]'s body: its arguments converted — the compiled tier's by [`fn_node_name`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_node_name_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let Some(n) = node_arg(seq, "fn:node-name")? else { return Ok(Vec::new()) };
    Ok(match n.kind() {
        NodeKind::Element | NodeKind::Attribute | NodeKind::ProcessingInstruction => {
            n.name().map(|q| vec![Item::Atomic(AtomicValue::QName(q.clone()))]).unwrap_or_default()
        }
        // F&O 3.1 §2.1 (dm:node-name): a namespace node's name is its
        // prefix, in no namespace; the default namespace's has none
        NodeKind::Namespace => match n.name() {
            Some(q) if !q.local.is_empty() => vec![Item::Atomic(AtomicValue::QName(crate::tree::QName::new(None, None, &q.local)))],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    })
}

/// fn:local-name-from-QName (F&O 3.1).
pub fn fn_local_name_from_qname<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:local-name-from-QName#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_local_name_from_qname_body(&seq)
}

/// [`fn_local_name_from_qname`]'s body: its arguments converted — the compiled tier's by [`fn_local_name_from_qname`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_local_name_from_qname_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    match zero_or_one(seq, "fn:local-name-from-QName")?.map(|i| i.atomize()).transpose()? {
        None => Ok(Vec::new()),
        Some(AtomicValue::QName(q)) => Ok(string(&q.local)),
        Some(AtomicValue::UntypedAtomic(_)) => Err(untyped_to_qname("fn:local-name-from-QName")),
        Some(a) => Err(XdmError::new("XPTY0004", format!("fn:local-name-from-QName: an {} is not an xs:QName", a.type_name()))),
    }
}

/// An untypedAtomic where an xs:QName argument is expected: the function
/// conversion rules do not cast to a namespace-sensitive type (XPath 3.1
/// §3.1.5.2, XPTY0117 — SaxonJ-HE 13.0 on probe p43 f02).
fn untyped_to_qname(what: &str) -> XdmError {
    XdmError::new("XPTY0117", format!("{what}: an xs:untypedAtomic does not convert to the namespace-sensitive xs:QName"))
}

/// The xs:QName an `xs:QName?` argument holds, or None for the empty sequence.
fn qname_arg<'a>(seq: &[Item<'_>], what: &str) -> XdmResult<Option<crate::tree::QName>> {
    match zero_or_one(seq, what)?.map(|i| i.atomize()).transpose()? {
        None => Ok(None),
        Some(AtomicValue::QName(q)) => Ok(Some(q)),
        Some(AtomicValue::UntypedAtomic(_)) => Err(untyped_to_qname(what)),
        Some(a) => Err(XdmError::new("XPTY0004", format!("{what}: an {} is not an xs:QName", a.type_name()))),
    }
}

/// fn:namespace-uri-from-QName (F&O 3.1): the namespace URI, "" for none.
/// An xs:anyURI in the spec; the kernel's value space carries it as the
/// string it is.
pub fn fn_namespace_uri_from_qname<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:namespace-uri-from-QName#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_namespace_uri_from_qname_body(&seq)
}

/// [`fn_namespace_uri_from_qname`]'s body: its arguments converted — the compiled tier's by [`fn_namespace_uri_from_qname`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_namespace_uri_from_qname_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    Ok(match qname_arg(seq, "fn:namespace-uri-from-QName")? {
        None => Vec::new(),
        Some(q) => string(q.namespace.as_deref().unwrap_or("")),
    })
}

/// fn:prefix-from-QName (F&O 3.1): the prefix, or the empty sequence when
/// the QName has none.
pub fn fn_prefix_from_qname<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:prefix-from-QName#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_prefix_from_qname_body(&seq)
}

/// [`fn_prefix_from_qname`]'s body: its arguments converted — the compiled tier's by [`fn_prefix_from_qname`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_prefix_from_qname_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    Ok(match qname_arg(seq, "fn:prefix-from-QName")? {
        Some(crate::tree::QName { prefix: Some(p), .. }) if !p.is_empty() => string(&p),
        _ => Vec::new(),
    })
}

/// fn:QName($paramURI, $paramQName) (F&O 3.1): a QName from a URI (empty
/// or `()` for none) and a lexical `prefix:local` or `local` — FOCA0002
/// when that is not a lexical QName, or has a prefix and no URI.
pub fn fn_qname<'d>(uri: &[Item<'_>], lexical: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:QName#2");
    let uri = coerce::entry_arg(sig, 0, uri, false)?;
    let lexical = coerce::entry_arg(sig, 1, lexical, false)?;
    fn_qname_body(&uri, &lexical)
}

/// [`fn_qname`]'s body: its arguments converted — the compiled tier's by [`fn_qname`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_qname_body<'d>(uri: &[Item<'_>], lexical: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let uri = zero_or_one(uri, "fn:QName")?.map(|i| i.string_value()).transpose()?.unwrap_or_default();
    let lex = match zero_or_one(lexical, "fn:QName")? {
        Some(i) => i.string_value()?,
        None => return Err(XdmError::new("XPTY0004", "fn:QName: $paramQName is the empty sequence")),
    };
    let lex = lex.trim();
    let (prefix, local) = match lex.split_once(':') {
        Some((p, l)) => (Some(p), l),
        None => (None, lex),
    };
    if !is_ncname(local) || prefix.is_some_and(|p| !is_ncname(p)) {
        return Err(XdmError::new("FOCA0002", format!("fn:QName: \"{lex}\" is not a lexical QName")));
    }
    if prefix.is_some() && uri.is_empty() {
        return Err(XdmError::new("FOCA0002", format!("fn:QName: \"{lex}\" has a prefix and no namespace URI")));
    }
    let ns = if uri.is_empty() { None } else { Some(uri.as_str()) };
    Ok(vec![Item::Atomic(AtomicValue::QName(crate::tree::QName::new(ns, prefix, local)))])
}

/// fn:root (F&O 3.1): the topmost ancestor-or-self.
pub fn fn_root<'d>(seq: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:root#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_root_body(&seq)
}

/// [`fn_root`]'s body: its arguments converted — the compiled tier's by [`fn_root`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_root_body<'d>(seq: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let Some(mut n) = node_arg(seq, "fn:root")? else { return Ok(Vec::new()) };
    while let Some(p) = n.parent() {
        n = p;
    }
    Ok(vec![Item::Node(n)])
}

/// fn:has-children (F&O 3.1).
pub fn fn_has_children<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:has-children#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_has_children_body(&seq)
}

/// [`fn_has_children`]'s body: its arguments converted — the compiled tier's by [`fn_has_children`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_has_children_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    Ok(boolean(node_arg(seq, "fn:has-children")?.map(|n| n.children().next().is_some()).unwrap_or(false)))
}

/// fn:nilled (F&O 3.1): false for an element — nothing this tier
/// builds or reads is validated, and an unvalidated element is not nilled
/// (the engine's answer) — and empty for any other node.
pub fn fn_nilled<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:nilled#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_nilled_body(&seq)
}

/// [`fn_nilled`]'s body: its arguments converted — the compiled tier's by [`fn_nilled`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_nilled_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    Ok(match node_arg(seq, "fn:nilled")? {
        Some(n) if n.kind() == NodeKind::Element => boolean(false),
        _ => Vec::new(),
    })
}

/// fn:path (F&O 3.1): `/` for a document node, then one step per
/// ancestor-or-self — `Q{uri}local[n]` for an element (n among its siblings
/// of the same expanded name), `@local` / `@Q{uri}local` for an attribute,
/// `text()[n]`, `comment()[n]`, `processing-instruction(name)[n]`,
/// `namespace::prefix` for a namespace node. A tree
/// whose root is not a document begins `Q{…/xpath-functions}root()`.
pub fn fn_path<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let Some(n) = node_arg(seq, "fn:path")? else { return Ok(Vec::new()) };
    let mut steps: Vec<String> = Vec::new();
    let mut cur = n;
    let mut parentless = false;
    loop {
        let parent = cur.parent();
        if cur.kind() != NodeKind::Document && parent.is_none() {
            // the root of a tree that is not a document: no step of its own
            parentless = true;
            break;
        }
        let step = match cur.kind() {
            NodeKind::Document => break,
            NodeKind::Attribute => {
                let q = cur.name().expect("an attribute has a name");
                match q.namespace.as_deref() {
                    Some(ns) if !ns.is_empty() => format!("@Q{{{ns}}}{}", q.local),
                    _ => format!("@{}", q.local),
                }
            }
            // `namespace::prefix`, and for the
            // default namespace `namespace::*[local-name()=""]`
            NodeKind::Namespace => match cur.name() {
                Some(q) => format!("namespace::{}", q.local),
                None => "namespace::*[Q{http://www.w3.org/2005/xpath-functions}local-name()=\"\"]".to_string(),
            },
            kind => {
                let same = |c: &NodeRef<'_>| -> bool {
                    c.kind() == kind
                        && match kind {
                            NodeKind::Element => c.name().zip(cur.name()).map(|(a, b)| a.same_expanded(b)).unwrap_or(false),
                            NodeKind::ProcessingInstruction => c.name().map(|q| &q.local) == cur.name().map(|q| &q.local),
                            _ => true,
                        }
                };
                let pos = match parent {
                    Some(p) => p.children().take_while(|c| !c.is_same(&cur)).filter(|c| same(c)).count() + 1,
                    None => 1,
                };
                match kind {
                    NodeKind::Element => {
                        let q = cur.name().expect("an element has a name");
                        format!("Q{{{}}}{}[{pos}]", q.namespace.as_deref().unwrap_or(""), q.local)
                    }
                    NodeKind::Text => format!("text()[{pos}]"),
                    NodeKind::Comment => format!("comment()[{pos}]"),
                    NodeKind::ProcessingInstruction => {
                        format!("processing-instruction({})[{pos}]", cur.name().map(|q| q.local.to_string()).unwrap_or_default())
                    }
                    _ => String::new(),
                }
            }
        };
        steps.push(step);
        cur = parent.expect("a node that is not a root has a parent");
    }
    steps.reverse();
    if parentless {
        let root = "Q{http://www.w3.org/2005/xpath-functions}root()";
        return Ok(string(&if steps.is_empty() { root.to_string() } else { format!("{root}/{}", steps.join("/")) }));
    }
    Ok(string(&format!("/{}", steps.join("/"))))
}

// ---- numeric ------------------------------------------------------------

#[derive(Clone, Copy)]
enum NumOp {
    Floor,
    Ceiling,
    Abs,
}

fn numeric_unary<'d>(seq: &[Item<'_>], op: NumOp, what: &str) -> XdmResult<Seq<'d>> {
    let Some(v) = zero_or_one(seq, what)?.map(|i| i.atomize()).transpose()? else { return Ok(Vec::new()) };
    match v {
        AtomicValue::Integer(i) => match op {
            NumOp::Abs => Ok(big_integer(i.abs())),
            _ => Ok(big_integer(i)),
        },
        AtomicValue::Decimal(d) => {
            let m = Int::pow10(d.scale);
            Ok(match op {
                NumOp::Floor => decimal_of(crate::value::Decimal::from_int(&d.unscaled.div_floor(&m).0)),
                NumOp::Ceiling => decimal_of(crate::value::Decimal::from_int(&d.unscaled.neg().div_floor(&m).0.neg())),
                NumOp::Abs => decimal_of(crate::value::Decimal { unscaled: d.unscaled.abs(), scale: d.scale }),
            })
        }
        AtomicValue::Double(x) => Ok(double(apply_f64(x, op))),
        AtomicValue::Float(x) => Ok(vec![Item::Atomic(AtomicValue::Float(apply_f64(x as f64, op) as f32))]),
        AtomicValue::UntypedAtomic(s) => Ok(double(apply_f64(untyped_to_double(&s)?, op))),
        a => Err(XdmError::new("XPTY0004", format!("{what}: an {} is not numeric", a.type_name()))),
    }
}

fn apply_f64(x: f64, op: NumOp) -> f64 {
    match op {
        NumOp::Floor => x.floor(),
        NumOp::Ceiling => x.ceil(),
        NumOp::Abs => x.abs(),
    }
}

/// fn:floor (F&O 3.1), the type kept.
pub fn fn_floor<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:floor#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_floor_body(&seq)
}

/// [`fn_floor`]'s body: its arguments converted — the compiled tier's by [`fn_floor`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_floor_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    numeric_unary(seq, NumOp::Floor, "fn:floor")
}

/// fn:ceiling (F&O 3.1), the type kept; ceiling(-0.5e0) is -0.
pub fn fn_ceiling<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:ceiling#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_ceiling_body(&seq)
}

/// [`fn_ceiling`]'s body: its arguments converted — the compiled tier's by [`fn_ceiling`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_ceiling_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    numeric_unary(seq, NumOp::Ceiling, "fn:ceiling")
}

/// fn:abs (F&O 3.1), the type kept.
pub fn fn_abs<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:abs#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_abs_body(&seq)
}

/// [`fn_abs`]'s body: its arguments converted — the compiled tier's by [`fn_abs`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_abs_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    numeric_unary(seq, NumOp::Abs, "fn:abs")
}

/// fn:round-half-to-even (F&O 3.1): as [`fn_round`], an exact half
/// going to the EVEN neighbour; a double at its exact value
/// (round-half-to-even(2.45e0, 1) is 2.5 — the double is 2.4500000000000001…).
pub fn fn_round_half_to_even<'d>(arg: &[Item<'_>], precision: Option<&[Item<'_>]>) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:round-half-to-even#2");
    let arg = coerce::entry_arg(sig, 0, arg, false)?;
    let precision = coerce::entry_opt(sig, 1, precision, false)?;
    fn_round_half_to_even_body(&arg, precision.as_deref())
}

/// [`fn_round_half_to_even`]'s body: its arguments converted — the compiled tier's by [`fn_round_half_to_even`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_round_half_to_even_body<'d>(arg: &[Item<'_>], precision: Option<&[Item<'_>]>) -> XdmResult<Seq<'d>> {
    let p: i64 = match precision {
        None => 0,
        Some(s) => integer_arg(s, "fn:round-half-to-even")?,
    };
    let Some(v) = zero_or_one(arg, "fn:round-half-to-even")?.map(|i| i.atomize()).transpose()? else { return Ok(Vec::new()) };
    match v {
        AtomicValue::Integer(i) => {
            if p >= 0 {
                return Ok(big_integer(i));
            }
            if -p > i.abs().to_string().len() as i64 + 1 {
                return Ok(integer(0));
            }
            // floor(i / m), then the half to the even neighbour
            let m = Int::pow10((-p) as u32);
            let (q, r) = i.div_rem(&m).expect("m > 0");
            let (q, r) = if r.is_negative() { (q.sub(&Int::from(1)), r.add(&m)) } else { (q, r) };
            let twice = r.mul(&Int::from(2));
            let odd = !q.div_rem(&Int::from(2)).expect("2 > 0").1.is_zero();
            let q = if twice > m || (twice == m && odd) { q.add(&Int::from(1)) } else { q };
            Ok(big_integer(q.mul(&m)))
        }
        AtomicValue::Decimal(d) => Ok(decimal_of(round_decimal(&d, p, true))),
        AtomicValue::Double(x) => Ok(double(round_double_exact(x, p, true))),
        AtomicValue::Float(x) => Ok(vec![Item::Atomic(AtomicValue::Float(round_double_exact(x as f64, p, true) as f32))]),
        AtomicValue::UntypedAtomic(s) => Ok(double(round_double_exact(untyped_to_double(&s)?, p, true))),
        a => Err(XdmError::new("XPTY0004", format!("fn:round-half-to-even: an {} is not numeric", a.type_name()))),
    }
}

// ---- booleans and sequences ---------------------------------------------

/// fn:empty (F&O 3.1).
pub fn fn_empty<'d>(seq: &[Item<'_>]) -> Seq<'d> {
    boolean(seq.is_empty())
}

/// fn:exists (F&O 3.1).
pub fn fn_exists<'d>(seq: &[Item<'_>]) -> Seq<'d> {
    boolean(!seq.is_empty())
}

/// fn:boolean (F&O 3.1): the effective boolean value.
pub fn fn_boolean<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    Ok(boolean(ebv(seq)?))
}

/// fn:reverse (F&O 3.1).
pub fn fn_reverse<'d>(seq: &[Item<'d>]) -> Seq<'d> {
    seq.iter().rev().cloned().collect()
}

/// fn:head (F&O 3.1).
pub fn fn_head<'d>(seq: &[Item<'d>]) -> Seq<'d> {
    seq.first().cloned().into_iter().collect()
}

/// fn:tail (F&O 3.1).
pub fn fn_tail<'d>(seq: &[Item<'d>]) -> Seq<'d> {
    seq.iter().skip(1).cloned().collect()
}

/// fn:remove (F&O 3.1): the item at POSITION removed; a position
/// outside the sequence removes nothing.
pub fn fn_remove<'d>(seq: &[Item<'d>], position: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:remove#2");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    let position = coerce::entry_arg(sig, 1, position, false)?;
    fn_remove_body(&seq, &position)
}

/// [`fn_remove`]'s body: its arguments converted — the compiled tier's by [`fn_remove`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_remove_body<'d>(seq: &[Item<'d>], position: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let p = integer_arg(position, "fn:remove")?;
    Ok(seq.iter().enumerate().filter(|(i, _)| (*i as i64) + 1 != p).map(|(_, it)| it.clone()).collect())
}

/// fn:insert-before (F&O 3.1): INSERTS before POSITION, clamped to
/// the ends (a position below 1 is the start, beyond the end the end).
pub fn fn_insert_before<'d>(seq: &[Item<'d>], position: &[Item<'_>], inserts: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:insert-before#3");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    let position = coerce::entry_arg(sig, 1, position, false)?;
    let inserts = coerce::entry_arg(sig, 2, inserts, false)?;
    fn_insert_before_body(&seq, &position, &inserts)
}

/// [`fn_insert_before`]'s body: its arguments converted — the compiled tier's by [`fn_insert_before`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_insert_before_body<'d>(seq: &[Item<'d>], position: &[Item<'_>], inserts: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let p = integer_arg(position, "fn:insert-before")?;
    let at = if p < 1 { 0 } else { ((p - 1) as usize).min(seq.len()) };
    let mut out: Seq<'d> = seq[..at].to_vec();
    out.extend(inserts.iter().cloned());
    out.extend(seq[at..].iter().cloned());
    Ok(out)
}

/// fn:subsequence (F&O 3.1): the items at positions p with
/// round(START) <= p (< round(START) + round(LENGTH)), fn:round's half
/// rounding up; a NaN bound selects nothing.
pub fn fn_subsequence<'d>(seq: &[Item<'d>], start: &[Item<'_>], length: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:subsequence#3");
    let seq = coerce::entry_arg(sig, 0, seq, compat)?;
    let start = coerce::entry_arg(sig, 1, start, compat)?;
    let length = coerce::entry_opt(sig, 2, length, compat)?;
    fn_subsequence_body(&seq, &start, length.as_deref(), compat)
}

/// [`fn_subsequence`]'s body: its arguments converted — the compiled tier's by [`fn_subsequence`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_subsequence_body<'d>(seq: &[Item<'d>], start: &[Item<'_>], length: Option<&[Item<'_>]>, compat: bool) -> XdmResult<Seq<'d>> {
    let s = round_half_up(double_arg(start, compat, "fn:subsequence")?);
    let end = match length {
        None => f64::INFINITY,
        Some(l) => s + round_half_up(double_arg(l, compat, "fn:subsequence")?),
    };
    Ok(seq
        .iter()
        .enumerate()
        .filter(|(i, _)| {
            let p = (*i + 1) as f64;
            p >= s && p < end
        })
        .map(|(_, it)| it.clone())
        .collect())
}

/// Equality as fn:index-of and fn:distinct-values ask it (F&O 3.1
/// §14.2.2, §14.2.1): the `eq' of the atomized values, an untypedAtomic compared as
/// a string, numbers by value across their types, and values of types that
/// cannot be compared simply unequal — never an error. NaN equals NaN only
/// when NAN_EQUAL (distinct-values' rule; index-of's `eq' never matches it).
fn atomic_equal(a: &AtomicValue, b: &AtomicValue, nan_equal: bool) -> bool {
    use AtomicValue::*;
    let as_string = |v: &AtomicValue| -> AtomicValue {
        match v {
            UntypedAtomic(s) => String(s.clone(), crate::value::StrType::Str),
            other => other.clone(),
        }
    };
    let (a, b) = (as_string(a), as_string(b));
    if is_numeric(&a) && is_numeric(&b) {
        let (x, y) = (number(&a), number(&b));
        if x.is_nan() || y.is_nan() {
            return nan_equal && x.is_nan() && y.is_nan();
        }
    }
    compare_atomic(&a, &b, Cmp::Eq).unwrap_or(false)
}

/// fn:distinct-values' equality ([`atomic_equal`], NaN equal to NaN), for
/// the F&O 4.0 functions defined by it: fn:all-equal, fn:all-different and
/// fn:duplicate-values (cl plan-0346 G6).
pub fn distinct_equal(a: &AtomicValue, b: &AtomicValue) -> bool {
    atomic_equal(a, b, true)
}

/// The bucket fn:distinct-values, fn:duplicate-values, fn:all-equal and
/// fn:all-different meet a value in (cl plan-0474, decision 761): a key
/// COARSER than [`distinct_equal`] and [`distinct_equal_40`], never finer
/// — every two values either calls equal share it — so a bucket's members
/// are still compared and no equal pair is lost. A number by its xs:float
/// rounding (a float meets a decimal or an integer as two xs:float values,
/// so the xs:double's own bits would part xs:float('0.1') from 0.1; -0 is
/// 0, NaN one key); a string, an untypedAtomic or an anyURI by STRING_KEY
/// of its characters (the collation's key, or the characters themselves);
/// a date, time or dateTime by its family and its place on the timeline
/// (the implicit timezone UTC, as compare_atomic applies it); a Gregorian
/// value by its kind and starting instant; a duration by its months and
/// nanoseconds, whatever its subtype (equal across them); a QName by its
/// expanded name; a binary by its octets; a boolean by itself.
pub fn distinct_key(v: &AtomicValue, string_key: impl FnOnce(&str) -> Vec<u8>) -> Vec<u8> {
    use AtomicValue::*;
    let instant = |tag: u8, x: f64| {
        let x = if x == 0.0 { 0.0 } else { x };
        [&[tag][..], &x.to_bits().to_be_bytes()].concat()
    };
    match v {
        String(s, _) | UntypedAtomic(s) | AnyUri(s) => [&b"s"[..], &string_key(s)].concat(),
        Integer(_) | DerivedInteger(..) | Decimal(_) | Double(_) | Float(_) => {
            let x = number(v) as f32;
            let bits = if x.is_nan() { f32::NAN.to_bits() } else if x == 0.0 { 0 } else { x.to_bits() };
            [&b"n"[..], &bits.to_be_bytes()].concat()
        }
        Boolean(b) => vec![b'b', *b as u8],
        Date(x) => instant(b'D', x.timeline_seconds(true)),
        Time(x) => instant(b'T', x.timeline_seconds(false)),
        DateTime(x) => instant(b'M', x.timeline_seconds(true)),
        G(k, x) => [k.type_name().as_bytes(), &crate::duration::timeline_nanos(x).to_be_bytes()].concat(),
        Duration(d) => [&b"d"[..], &d.months.to_be_bytes(), &d.nanos.to_be_bytes()].concat(),
        QName(q) => [&b"q"[..], q.namespace.as_deref().unwrap_or("").as_bytes(), &[0], q.local.as_bytes()].concat(),
        HexBinary(o) | Base64Binary(o) => [&b"x"[..], o].concat(),
    }
}

/// fn:index-of (F&O 3.1), the codepoint collation.
pub fn fn_index_of<'d>(seq: &[Item<'_>], search: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:index-of#2");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    let search = coerce::entry_arg(sig, 1, search, false)?;
    fn_index_of_body(&seq, &search)
}

/// [`fn_index_of`]'s body: its arguments converted — the compiled tier's by [`fn_index_of`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_index_of_body<'d>(seq: &[Item<'_>], search: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    fn_index_of_collated(seq, search, None)
}

/// Whether V is compared by a collation where one is in force: an
/// xs:string, an xs:untypedAtomic (compared as a string) or an xs:anyURI
/// (promoted to one), F&O 3.1 §14.2.1's and F&O 3.1 §14.2.2's values.
fn string_like(v: &AtomicValue) -> bool {
    matches!(v, AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_))
}

/// [`atomic_equal`] under collation C (None the codepoint one): two
/// string-like values by C, every other pair by 3.1's eq as before (cl
/// plan-0536, decision 879; the engine's comparison under
/// CALL-WITH-COLLATION).
fn collated_equal(a: &AtomicValue, b: &AtomicValue, nan_equal: bool, c: Option<&crate::collation::Collation>) -> bool {
    match c {
        Some(c) if string_like(a) && string_like(b) => crate::collation::compare(&a.string_value(), &b.string_value(), c).is_eq(),
        _ => atomic_equal(a, b, nan_equal),
    }
}

/// [`fn_index_of_body`] under collation C (F&O 3.1 §14.2.2 fn:index-of:
/// `the collation used ... is determined according to the rules in 5.3.5'),
/// None the codepoint one.
pub fn fn_index_of_collated<'d>(seq: &[Item<'_>], search: &[Item<'_>], c: Option<&crate::collation::Collation>) -> XdmResult<Seq<'d>> {
    let s = match search {
        [one] => one.atomize()?,
        _ => return Err(XdmError::new("XPTY0004", "fn:index-of: the search value must be one atomic value")),
    };
    Ok(seq
        .iter()
        .enumerate()
        .filter_map(|(i, it)| match it.atomize() {
            Ok(a) if collated_equal(&a, &s, false, c) => Some(Ok(Item::Atomic(AtomicValue::Integer(Int::from(i as i64 + 1))))),
            Ok(_) => None,
            Err(e) => Some(Err(e)),
        })
        .collect::<XdmResult<Seq<'d>>>()?)
}

/// fn:distinct-values (F&O 3.1): the first of each group of equal
/// values, in order of first occurrence — the engine's order.
pub fn fn_distinct_values<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:distinct-values#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_distinct_values_body(&seq)
}

/// [`fn_distinct_values`]'s body: its arguments converted — the compiled tier's by [`fn_distinct_values`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_distinct_values_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    fn_distinct_values_collated(seq, None)
}

/// [`fn_distinct_values_body`] under collation C (F&O 3.1 §14.2.1
/// fn:distinct-values: `the collation used ... is determined according to
/// the rules in 5.3.5'; cl plan-0536, decision 879), None the codepoint one:
/// a string-like value bucketed by C's key and met by C.
pub fn fn_distinct_values_collated<'d>(seq: &[Item<'_>], c: Option<&crate::collation::Collation>) -> XdmResult<Seq<'d>> {
    // each value compared only with the values kept under its key (cl
    // plan-0474, decision 761: linear where every value was compared with
    // every one kept), in order of first occurrence
    let mut kept: Vec<AtomicValue> = Vec::new();
    let mut buckets: std::collections::HashMap<Vec<u8>, Vec<usize>> = std::collections::HashMap::new();
    for it in seq {
        let v = it.atomize()?;
        let members = buckets.entry(distinct_key(&v, |s| match c {
            None => s.as_bytes().to_vec(),
            Some(_) => crate::collation::key_octets(s, c),
        }))
        .or_default();
        // each value's comparisons against the deadline (cl plan-0469,
        // decision 752)
        crate::metered::due_running(members.len() + 1, "fn:distinct-values")?;
        if !members.iter().any(|&k| collated_equal(&kept[k], &v, true, c)) {
            members.push(kept.len());
            kept.push(v);
        }
    }
    Ok(kept.into_iter().map(Item::Atomic).collect())
}

// ---- aggregates ---------------------------------------------------------

/// The values fn:min / fn:max compare (F&O 3.1): atomized,
/// an untypedAtomic cast to xs:double; numbers promoted to their least
/// common type; a mixture of incomparable types is FORG0006.
fn min_max<'d>(seq: &[Item<'_>], max: bool, what: &str) -> XdmResult<Seq<'d>> {
    if seq.is_empty() {
        return Ok(Vec::new());
    }
    let mut vals: Vec<AtomicValue> = Vec::with_capacity(seq.len());
    for it in seq {
        vals.push(match it.atomize()? {
            AtomicValue::UntypedAtomic(s) => AtomicValue::Double(untyped_to_double(&s)?),
            v => v,
        });
    }
    let all_numeric = vals.iter().all(is_numeric);
    if all_numeric {
        let any_double = vals.iter().any(|v| matches!(v, AtomicValue::Double(_)));
        let any_float = vals.iter().any(|v| matches!(v, AtomicValue::Float(_)));
        let any_decimal = vals.iter().any(|v| matches!(v, AtomicValue::Decimal(_)));
        if any_double || any_float {
            let xs: Vec<f64> = vals.iter().map(number).collect();
            let out = |x: f64| if any_double { double(x) } else { vec![Item::Atomic(AtomicValue::Float(x as f32))] };
            if xs.iter().any(|x| x.is_nan()) {
                return Ok(out(f64::NAN));
            }
            let pick = xs.iter().copied().fold(xs[0], |acc, x| if (max && x > acc) || (!max && x < acc) { x } else { acc });
            return Ok(out(pick));
        }
        // integers and decimals: exact, compare as decimals
        let as_dec = |v: &AtomicValue| -> XdmResult<crate::value::Decimal> {
            match v {
                AtomicValue::Integer(i) => Ok(crate::value::Decimal::from_int(i)),
                AtomicValue::Decimal(d) => Ok(d.clone()),
                _ => unreachable!("numeric and not double"),
            }
        };
        let mut best = &vals[0];
        for v in &vals[1..] {
            let ord = compare_atomic(v, best, if max { Cmp::Gt } else { Cmp::Lt })?;
            if ord {
                best = v;
            }
        }
        return Ok(if any_decimal {
            decimal_of(as_dec(best)?)
        } else {
            vec![Item::Atomic(best.clone())]
        });
    }
    let mut best = vals[0].clone();
    for v in &vals[1..] {
        let better = compare_atomic(v, &best, if max { Cmp::Gt } else { Cmp::Lt })
            .map_err(|_| XdmError::new("FORG0006", format!("{what}: values of incomparable types")))?;
        if better {
            best = v.clone();
        }
    }
    Ok(vec![Item::Atomic(best)])
}

/// fn:max (F&O 3.1).
pub fn fn_max<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:max#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_max_body(&seq)
}

/// [`fn_max`]'s body: its arguments converted — the compiled tier's by [`fn_max`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_max_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    min_max(seq, true, "fn:max")
}

/// fn:min (F&O 3.1).
pub fn fn_min<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:min#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_min_body(&seq)
}

/// [`fn_min`]'s body: its arguments converted — the compiled tier's by [`fn_min`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_min_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    min_max(seq, false, "fn:min")
}

/// fn:avg (F&O 3.1): fn:sum divided by the count, empty for the
/// empty sequence.
pub fn fn_avg<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:avg#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_avg_body(&seq)
}

/// [`fn_avg`]'s body: its arguments converted — the compiled tier's by [`fn_avg`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_avg_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    if seq.is_empty() {
        return Ok(Vec::new());
    }
    // an untypedAtomic is read as an xs:double, FORG0001 when it is none
    // (F&O 3.1 §14.4.1; fn-avg-mix-args-066), not as NaN: the interpreter's
    // reading, which the compiled tier now shares (plan-0134 S2)
    let read: Seq<'_> = seq
        .iter()
        .map(|i| match i {
            Item::Atomic(AtomicValue::UntypedAtomic(_)) => i.atomize().and_then(|a| coerce::cast_atomic(a, "double")).map(Item::Atomic),
            other => Ok(other.clone()),
        })
        .collect::<XdmResult<_>>()?;
    let seq = read.as_slice();
    let total = fn_sum_body(seq)?;
    arith(&total, &integer(seq.len() as i64), Arith::Div, false)
}

// ---- strings ------------------------------------------------------------

/// fn:codepoints-to-string (F&O 3.1): FOCH0001 for a codepoint that
/// is not an XML character.
pub fn fn_codepoints_to_string<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:codepoints-to-string#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_codepoints_to_string_body(&seq)
}

/// [`fn_codepoints_to_string`]'s body: its arguments converted — the compiled tier's by [`fn_codepoints_to_string`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_codepoints_to_string_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    fn_codepoints_to_string_in(seq, false)
}

/// fn:codepoints-to-string under XML 1.0's Char, or XML 1.1's when XML11:
/// every code point but NUL and the surrogates and U+FFFE / U+FFFF (XML 1.1
/// §2.2 Char, which admits the restricted characters #x1-#x1F and
/// #x7F-#x9F), what a processor supporting XML 1.1 accepts (F&O 3.1 §5.2.1).
pub fn fn_codepoints_to_string_in<'d>(seq: &[Item<'_>], xml11: bool) -> XdmResult<Seq<'d>> {
    let mut out = String::new();
    for it in seq {
        let cp = integer_arg(std::slice::from_ref(it), "fn:codepoints-to-string")?;
        let ok = if xml11 {
            matches!(cp, 0x1..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
        } else {
            matches!(cp, 0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
        };
        match (ok, u32::try_from(cp).ok().and_then(char::from_u32)) {
            (true, Some(c)) => out.push(c),
            _ => return Err(XdmError::new("FOCH0001", format!("fn:codepoints-to-string: {cp} is not an XML character"))),
        }
    }
    Ok(string(&out))
}

/// fn:string-to-codepoints (F&O 3.1).
pub fn fn_string_to_codepoints<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:string-to-codepoints#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_string_to_codepoints_body(&seq)
}

/// [`fn_string_to_codepoints`]'s body: its arguments converted — the compiled tier's by [`fn_string_to_codepoints`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_string_to_codepoints_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let s = match zero_or_one(seq, "fn:string-to-codepoints")? {
        None => return Ok(Vec::new()),
        Some(it) => it.string_value()?,
    };
    Ok(s.chars().map(|c| Item::Atomic(AtomicValue::Integer(Int::from(c as i64)))).collect())
}

/// fn:compare (F&O 3.1), the codepoint collation: -1, 0 or 1, or
/// empty when either argument is.
pub fn fn_compare<'d>(a: &[Item<'_>], b: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:compare#2");
    let a = coerce::entry_arg(sig, 0, a, false)?;
    let b = coerce::entry_arg(sig, 1, b, false)?;
    fn_compare_body(&a, &b)
}

/// [`fn_compare`]'s body: its arguments converted — the compiled tier's by [`fn_compare`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_compare_body<'d>(a: &[Item<'_>], b: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    match (zero_or_one(a, "fn:compare")?, zero_or_one(b, "fn:compare")?) {
        (Some(x), Some(y)) => Ok(integer(match x.string_value()?.cmp(&y.string_value()?) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => 1,
        })),
        _ => Ok(Vec::new()),
    }
}

/// fn:codepoint-equal (F&O 3.1).
pub fn fn_codepoint_equal<'d>(a: &[Item<'_>], b: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    match (zero_or_one(a, "fn:codepoint-equal")?, zero_or_one(b, "fn:codepoint-equal")?) {
        (Some(x), Some(y)) => Ok(boolean(x.string_value()? == y.string_value()?)),
        _ => Ok(Vec::new()),
    }
}

/// fn:normalize-unicode (F&O 3.1) with the forms the kernel has:
/// NFC (the default), FULLY-NORMALIZED (optional in 3.1 and 4.0;
/// crate::unicode::Form::FullyNormalized cites both, plan-0064 S1) and ""
/// (no normalization). The printer doors the others by name; an unknown
/// form is FOCH0003.
pub fn fn_normalize_unicode<'d>(seq: &[Item<'_>], form: &str) -> XdmResult<Seq<'d>> {
    let s = match zero_or_one(seq, "fn:normalize-unicode")? {
        None => return Ok(string("")),
        Some(it) => it.string_value()?,
    };
    match form.trim().to_ascii_uppercase().as_str() {
        "NFC" => Ok(string(&crate::unicode::nfc(&s))),
        "FULLY-NORMALIZED" => Ok(string(&crate::unicode::normalize(&s, crate::unicode::Form::FullyNormalized))),
        "" => Ok(string(&s)),
        other => Err(XdmError::new("FOCH0003", format!("fn:normalize-unicode: `{other}` is not a normalization form this processor supports"))),
    }
}

// ---- node sets ----------------------------------------------------------

fn nodes_of<'d>(seq: &[Item<'d>], what: &str) -> XdmResult<Vec<NodeRef<'d>>> {
    seq.iter()
        .map(|i| i.as_node().ok_or_else(|| XdmError::new("XPTY0004", format!("{what}: an item is not a node"))))
        .collect()
}

fn is_ancestor_of(a: NodeRef<'_>, n: NodeRef<'_>) -> bool {
    let mut cur = n.parent();
    while let Some(p) = cur {
        if p.is_same(&a) {
            return true;
        }
        cur = p.parent();
    }
    false
}

/// fn:outermost (F&O 3.1): the nodes with no ancestor among them,
/// in document order.
pub fn fn_outermost<'d>(seq: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:outermost#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_outermost_body(&seq)
}

/// [`fn_outermost`]'s body: its arguments converted — the compiled tier's by [`fn_outermost`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_outermost_body<'d>(seq: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let nodes = nodes_of(seq, "fn:outermost")?;
    let keep: Seq<'d> = nodes
        .iter()
        .filter(|n| !nodes.iter().any(|a| is_ancestor_of(*a, **n)))
        .map(|n| Item::Node(*n))
        .collect();
    Ok(in_document_order_unique(keep))
}

/// fn:innermost (F&O 3.1): the nodes that are no ancestor of
/// another among them, in document order.
pub fn fn_innermost<'d>(seq: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:innermost#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_innermost_body(&seq)
}

/// [`fn_innermost`]'s body: its arguments converted — the compiled tier's by [`fn_innermost`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_innermost_body<'d>(seq: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let nodes = nodes_of(seq, "fn:innermost")?;
    let keep: Seq<'d> = nodes
        .iter()
        .filter(|a| !nodes.iter().any(|n| is_ancestor_of(**a, *n)))
        .map(|n| Item::Node(*n))
        .collect();
    Ok(in_document_order_unique(keep))
}

fn in_document_order_unique<'d>(mut out: Seq<'d>) -> Seq<'d> {
    out.sort_by_key(|i| i.as_node().map(|n| n.order_key()).unwrap_or((0, 0)));
    out.dedup_by(|a, b| match (a.as_node(), b.as_node()) {
        (Some(x), Some(y)) => x.is_same(&y),
        _ => false,
    });
    out
}

// ---- generate-id --------------------------------------------------------

thread_local! {
    /// The numbers fn:generate-id has handed out in this transformation, by
    /// node identity, in the ORDER they were asked for — the engine's
    /// %GENERATE-ID-NUMBER, so the two tiers spell the same ids.
    static GENERATED_IDS: std::cell::RefCell<Vec<((u64, u64), usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Forget every generated id — the start of a transformation.
pub fn generate_id_reset() {
    GENERATED_IDS.with(|ids| ids.borrow_mut().clear());
}

/// fn:generate-id (F&O 3.1 / XSLT 3.0): `id<n>`, n the node's
/// number in the order this transformation asked; "" for the empty
/// sequence.
pub fn fn_generate_id<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:generate-id#1");
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_generate_id_body(&seq)
}

/// [`fn_generate_id`]'s body: its arguments converted — the compiled tier's by [`fn_generate_id`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_generate_id_body<'d>(seq: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let Some(n) = node_arg(seq, "fn:generate-id")? else { return Ok(string("")) };
    let key = n.order_key();
    let number = GENERATED_IDS.with(|ids| {
        let mut ids = ids.borrow_mut();
        match ids.iter().find(|(k, _)| *k == key) {
            Some((_, num)) => *num,
            None => {
                let num = ids.len() + 1;
                ids.push((key, num));
                num
            }
        }
    });
    Ok(string(&format!("id{number}")))
}

// ---- node comparisons ---------------------------------------------------

/// The node comparisons `is`, `<<`, `>>` (XPath 3.1 §3.7.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeCmp {
    Is,
    Precedes,
    Follows,
    /// XPath 4.0's `is-not' (spec:xpath-40#id-node-comparisons “Node
    /// Comparisons”; cl plan-0360).
    IsNot,
}

/// A node comparison: empty when either operand is empty, XPTY0004 when
/// either is not a single node; otherwise identity or document order.
pub fn node_compare<'d>(a: &[Item<'_>], b: &[Item<'_>], op: NodeCmp) -> XdmResult<Seq<'d>> {
    let (x, y) = match (node_arg(a, "a node comparison")?, node_arg(b, "a node comparison")?) {
        (Some(x), Some(y)) => (x, y),
        _ => return Ok(Vec::new()),
    };
    Ok(boolean(match op {
        NodeCmp::Is => x.is_same(&y),
        NodeCmp::IsNot => !x.is_same(&y),
        NodeCmp::Precedes => x.order_key() < y.order_key(),
        NodeCmp::Follows => x.order_key() > y.order_key(),
    }))
}
