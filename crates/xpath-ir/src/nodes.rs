//! Node functions (F&O 3.1 §2, §14.5, §10.2): the ones the kernel has no
//! body for — innermost, outermost, lang, id, idref, element-with-id,
//! generate-id, in-scope-prefixes, namespace-uri-for-prefix, resolve-QName.
//! IDs are the DTD's (an attribute declared ID, IDREF or IDREFS; xml:id is
//! an ID), as the kernel's parser now records them.

use crate::eval::doc_order;
use xdm::rt::{self, Item, Seq};
use xdm::tree::AttrType;
use xdm::{AtomicValue, NodeKind, NodeRef, QName, XdmError, XdmResult};

fn nodes<'d>(seq: &[Item<'d>], what: &str) -> XdmResult<Vec<NodeRef<'d>>> {
    seq.iter().map(|i| i.as_node().ok_or_else(|| XdmError::new("XPTY0004", format!("{what}: an item that is not a node")))).collect()
}

fn one_node<'d>(seq: &[Item<'d>], what: &str) -> XdmResult<NodeRef<'d>> {
    match seq {
        [Item::Node(n)] => Ok(*n),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: the argument is not one node"))),
    }
}

fn is_ancestor(a: NodeRef<'_>, d: NodeRef<'_>) -> bool {
    let mut p = d.parent();
    while let Some(x) = p {
        if x.is_same(&a) {
            return true;
        }
        p = x.parent();
    }
    false
}

/// fn:innermost (F&O 3.1 §14.5.4): the nodes no other is a descendant of.
pub fn innermost<'d>(seq: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let ns = nodes(seq, "fn:innermost")?;
    let mut keep: Seq<'d> = Vec::new();
    for n in &ns {
        // each node's tests against the others against the deadline (cl
        // plan-0469, decision 752: they are quadratic)
        xdm::metered::due_n(ns.len(), "fn:innermost")?;
        if !ns.iter().any(|m| is_ancestor(*n, *m)) {
            keep.push(Item::Node(*n));
        }
    }
    Ok(doc_order(keep))
}

/// fn:outermost (F&O 3.1 §14.5.5): the nodes no other is an ancestor of.
pub fn outermost<'d>(seq: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let ns = nodes(seq, "fn:outermost")?;
    let mut keep: Seq<'d> = Vec::new();
    for n in &ns {
        xdm::metered::due_n(ns.len(), "fn:outermost")?;
        if !ns.iter().any(|m| is_ancestor(*m, *n)) {
            keep.push(Item::Node(*n));
        }
    }
    Ok(doc_order(keep))
}

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// fn:lang (F&O 3.1 §14.5.8): the nearest xml:lang, equal to TESTLANG or
/// beginning with it and a hyphen, case ignored.
pub fn lang<'d>(test: &[Item<'d>], node: NodeRef<'d>) -> XdmResult<Seq<'d>> {
    let t = match test {
        [] => String::new(),
        [one] => one.string_value()?,
        _ => return Err(XdmError::new("XPTY0004", "fn:lang: more than one test language")),
    };
    let mut cur = Some(node);
    while let Some(n) = cur {
        if let Some(a) = n.attributes().find(|a| a.name().is_some_and(|q| q.namespace.as_deref() == Some(XML_NS) && &*q.local == "lang")) {
            let v = a.string_value().to_lowercase();
            let t = t.to_lowercase();
            return Ok(rt::boolean(v == t || v.strip_prefix(&t).is_some_and(|r| r.starts_with('-'))));
        }
        cur = n.parent();
    }
    Ok(rt::boolean(false))
}

fn root_document<'d>(n: NodeRef<'d>, what: &str) -> XdmResult<NodeRef<'d>> {
    let mut r = n;
    while let Some(p) = r.parent() {
        r = p;
    }
    if r.kind() != NodeKind::Document {
        return Err(XdmError::new("FODC0001", format!("{what}: the node is not in a tree rooted at a document node")));
    }
    Ok(r)
}

fn tokens(seq: &[Item<'_>]) -> XdmResult<Vec<String>> {
    let mut out = Vec::new();
    for i in seq {
        out.extend(i.string_value()?.split_whitespace().map(str::to_string));
    }
    Ok(out)
}

/// fn:id and fn:element-with-id (F&O 3.1 §14.5.2-3): the elements whose ID
/// is one of the tokens of IDREFS, in the tree of NODE, in document order.
/// The tree is untyped, so the two answer alike: the element an ID
/// attribute is on.
pub fn id<'d>(idrefs: &[Item<'d>], node: NodeRef<'d>, what: &str) -> XdmResult<Seq<'d>> {
    let root = root_document(node, what)?;
    let want = tokens(idrefs)?;
    let mut out: Seq<'d> = Vec::new();
    let mut found: Vec<String> = Vec::new();
    for e in root.descendants() {
        if e.kind() != NodeKind::Element {
            continue;
        }
        for a in e.attributes() {
            if a.attr_type() == Some(AttrType::Id) {
                let v = a.string_value();
                let v = v.trim();
                if want.iter().any(|w| w == v) && !found.iter().any(|f| f == v) {
                    found.push(v.to_string());
                    out.push(Item::Node(e));
                }
            }
        }
    }
    Ok(doc_order(out))
}

/// fn:idref (F&O 3.1 §14.5.4): the IDREF and IDREFS attributes in the tree
/// of NODE that refer to one of the IDS.
pub fn idref<'d>(ids: &[Item<'d>], node: NodeRef<'d>) -> XdmResult<Seq<'d>> {
    let root = root_document(node, "fn:idref")?;
    let want: Vec<String> = ids.iter().map(|i| i.string_value().map(|s| s.trim().to_string())).collect::<XdmResult<_>>()?;
    let mut out: Seq<'d> = Vec::new();
    for e in root.descendants() {
        for a in e.attributes() {
            if matches!(a.attr_type(), Some(AttrType::IdRef | AttrType::IdRefs)) && a.string_value().split_whitespace().any(|t| want.iter().any(|w| w == t)) {
                out.push(Item::Node(a));
            }
        }
    }
    Ok(doc_order(out))
}

/// fn:generate-id (F&O 3.1 §14.5.? ): an NCName unique to the node, the
/// same for the same node.
pub fn generate_id<'d>(seq: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    match seq {
        [] => Ok(rt::string("")),
        [Item::Node(n)] => {
            let (d, i) = n.order_key();
            Ok(rt::string(&format!("d{d}n{i}")))
        }
        _ => Err(XdmError::new("XPTY0004", "fn:generate-id: the argument is not a node")),
    }
}

/// The in-scope namespaces of an element, `xml` included.
fn in_scope(e: NodeRef<'_>) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = e.in_scope_namespaces().into_iter().map(|(p, u)| (p.to_string(), u.to_string())).collect();
    if !v.iter().any(|(p, _)| p == "xml") {
        v.push(("xml".into(), XML_NS.into()));
    }
    v.retain(|(_, u)| !u.is_empty());
    v
}

pub fn in_scope_prefixes<'d>(e: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let n = one_node(e, "fn:in-scope-prefixes")?;
    if n.kind() != NodeKind::Element {
        return Err(XdmError::new("XPTY0004", "fn:in-scope-prefixes: not an element"));
    }
    Ok(in_scope(n).into_iter().map(|(p, _)| Item::Atomic(AtomicValue::string(&p))).collect())
}

pub fn namespace_uri_for_prefix<'d>(prefix: &[Item<'d>], e: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let p = match prefix {
        [] => String::new(),
        [one] => one.string_value()?,
        _ => return Err(XdmError::new("XPTY0004", "fn:namespace-uri-for-prefix: more than one prefix")),
    };
    let n = one_node(e, "fn:namespace-uri-for-prefix")?;
    Ok(in_scope(n).into_iter().find(|(q, _)| *q == p).map(|(_, u)| vec![Item::Atomic(AtomicValue::AnyUri(u.into()))]).unwrap_or_default())
}

/// fn:resolve-QName (F&O 3.1 §10.2.1): a lexical QName read in the
/// element's in-scope namespaces; FOCA0002 for no lexical QName, FONS0004
/// for a prefix the element does not bind.
pub fn resolve_qname<'d>(qname: &[Item<'d>], e: &[Item<'d>]) -> XdmResult<Seq<'d>> {
    let lex = match qname {
        [] => return Ok(Vec::new()),
        [one] => one.string_value()?,
        _ => return Err(XdmError::new("XPTY0004", "fn:resolve-QName: more than one name")),
    };
    let n = one_node(e, "fn:resolve-QName")?;
    let (prefix, local) = match lex.split_once(':') {
        Some((p, l)) => (Some(p), l),
        None => (None, lex.as_str()),
    };
    if !rt::is_ncname(local) || prefix.is_some_and(|p| !rt::is_ncname(p)) {
        return Err(XdmError::new("FOCA0002", format!("fn:resolve-QName: \"{lex}\" is not a lexical QName")));
    }
    let ns = in_scope(n);
    let uri = match prefix {
        None => ns.iter().find(|(p, _)| p.is_empty()).map(|(_, u)| u.clone()),
        Some(p) => Some(ns.iter().find(|(q, _)| q == p).map(|(_, u)| u.clone()).ok_or_else(|| XdmError::new("FONS0004", format!("fn:resolve-QName: the prefix {p} is not in scope")))?),
    };
    Ok(vec![Item::Atomic(AtomicValue::QName(QName::new(uri.as_deref(), prefix, local)))])
}
