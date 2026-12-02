//! A pending update list as data (cl plan-0433, decisions 703(b) and 713):
//! the form cl tools/pul-wire.lisp writes, decoded, re-encoded byte for
//! byte, and applied by a RECEIVER to its own copy of the base.
//!
//! In every tier since cl plan-0457 (decision 731; ADMISSION.md: the
//! receiver un-parked, for the scene runtime). It holds the receiver, not
//! the facility: no updating expression is read or evaluated here — the CL
//! engine evaluated the query and exported its list, or this port's
//! evaluator did ([`crate::update`], every form since cl plan-0573); this
//! side checks it and applies it.
//!
//! THE DEVICE CONTRACT (cl plan-0457; xforms' tests/pul_receiver_0444.rs
//! the_device_contract holds each clause): storage is the host's to grant —
//! [`apply`], and [`apply_granted`] with no grant, refuse a list holding a
//! put before its first edit (`xquf-put-ungranted'); an attribute named
//! xml:id is an ID by its name whatever reached it (cl plan-0456, decision
//! 732: XDM 3.1's `always true for attributes named xml:id', the CL
//! engine's one judgment); a rename keeps the bindings the element held, a
//! carried copy as a parse (cl plan-0456, decision 733; XQUF 3.0 §8.1.11).
//!
//! THE FORM, version 1 (pul-wire.lisp's header says it in full): a list of
//! primitives, each its XQUF 3.0 §8.1 kind, its target as an ADDRESS into
//! the tree as it was before any primitive applied (XQUF 3.0 §2.5), its
//! content in the canonical XDM form ([`XNode`]), its value and its
//! evaluation order; the list its inherit-namespaces, its revalidation mode
//! and its bases' identities (SHA-256 of each base's canonical text).
//! VERSION 2 (cl plan-0443, the export of every update case) adds a node's
//! typed properties ([`Typed`]), each base's SOURCE (an index into the
//! sources the receiver holds itself) or TREE (a copy's, a constructed
//! node's), a put's params, and the statement that insertInto puts its nodes
//! last (`insert-into'); both versions decode and re-encode byte for byte.
//!
//! THE RECEIVER ([`apply_granted`]; cl plan-0444, decision 717(b): cl
//! plan-0433 R2, F1's order step 0) applies XQUF 3.0 §8.1's twelve
//! primitives over typed trees as the CL engine's XQ::APPLY-PRIMITIVE does
//! (setToUntyped and removeType, XQUF 3.0 §8.2.6 and §8.2.5, included). It
//! refuses before its first edit: another format, a revalidation mode other
//! than the one it is handed ([`apply_in_mode`]; skip for the device's
//! [`apply_granted`], which holds a strict or lax list not received,
//! `xquf-owed-unreceived'), a base whose digest is not the list's, an address that names
//! nothing or a node of another kind, a put where the host has granted no
//! storage (`xquf-put-ungranted'), and XQUF 3.0 §8.2.3's checks — XUDY0015,
//! XUDY0016, XUDY0017, XUDY0031, XUDY0024 (upd:compatibilityCheck) and
//! XUDY0021 (the end state's attributes) — its own, never the sender's.
//! Then the groups in order, adjacent text merged, and the puts
//! serialized, each admitted by the host's grant (FODC0016 otherwise). ALL
//! OR NOTHING, as cl plan-0440 makes the engine's: the edits reach the
//! caller's trees only once everything has held, and the puts come back
//! staged for the host to write.
//!
//! REVALIDATION (cl plan-0500, decision 813; cl plan-0480 R2): a list the
//! engine applied in strict or lax mode (XQUF 3.0 §3.1, which the CL engine
//! supports since cl plan-0480) is accepted when the receiver is handed that
//! mode — the host's statement of it, the export's — and applied as a skip
//! list is. The receiver does NOT revalidate: that stays on CL's side. Its
//! after-document is the tree after the primitives, upd:removeType's
//! annotations on it (XQUF 3.0 §8.2.5), and it hands back, in [`Applied`],
//! the bases holding a node upd:removeType marked for revalidation, for the
//! host to have revalidated in that mode (XQUF 3.0 §8.2.4): whether the
//! tree is valid, or revalidation refuses it (XQDY0027), is not decided here.
//! [`apply_in_mode`] is the door of a host holding a channel to CL — today
//! the harness's round trip ([`owed_form`], [`receive_revalidated`]), the
//! oracle path. THE DEVICE has none (cl plan-0529, decision 865): its doors
//! ([`apply`], [`apply_granted`], [`apply_limited`]) hold a strict or lax
//! list NOT RECEIVED, refused by name before anything is edited
//! ([`OWED_UNRECEIVED`]), until the scene runtime's sync carries the
//! handover and CL's answer.
//!
//! The digest is the host's to supply (the
//! xforms crate's SHA-256 in the tests): this crate holds no hash.

use crate::json::Json;
use xdm::tree::AttrType;
use xdm::{Node, NodeKind, NodeRef};

pub const XS: &str = "http://www.w3.org/2001/XMLSchema";

/// A node's name: (prefix, local, URI), "" for none.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub prefix: String,
    pub local: String,
    pub uri: String,
}

/// The typed properties version 2 writes beside a node's type (cl
/// plan-0443; XDM 3.1 §6.2.1, §6.3.1): an element's nilled, is-id and
/// is-idrefs, an attribute's is-id and is-idrefs (its `nilled' unused). A
/// version 1 tree carries none: `None' on its nodes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Typed {
    pub nilled: bool,
    pub is_id: bool,
    pub is_idrefs: bool,
}

/// A node in the canonical XDM form: an element's in-scope namespaces
/// (xml left out) sorted by prefix, its attributes by URI then local name.
#[derive(Clone, Debug, PartialEq)]
pub enum XNode {
    Document { children: Vec<XNode> },
    Element { name: Name, ty: String, typed: Option<Typed>, namespaces: Vec<(String, String)>, attributes: Vec<XNode>, children: Vec<XNode> },
    Attribute { name: Name, ty: String, typed: Option<Typed>, value: String },
    Text(String),
    Comment(String),
    Pi { target: String, value: String },
}

/// Why a list was not applied; nothing was edited.
#[derive(Clone, Debug, PartialEq)]
pub enum PulError {
    /// Not a version 1 or 2 list, or a member missing or of the wrong shape.
    Malformed(String),
    /// A base is not the state the list was computed against.
    Base(usize),
    /// A revalidation mode other than the one the receiver was handed, or
    /// none of XQUF 3.0 §3.1's three: the list's mode and the handed one.
    Revalidation(String),
    /// An address naming nothing, or a node of another kind.
    Address(String),
    /// A kind the receiver does not apply, or a put's serialization
    /// parameter it does not know.
    NotYet(String),
    /// A put, and the host has granted no storage (`xquf-put-ungranted').
    Ungranted(String),
    /// A strict or lax list on the device, which has no channel to CL to
    /// have it revalidated (`xquf-owed-unreceived').
    NotReceived(String),
    /// A dynamic error of the specification's, by its code.
    Code(&'static str, String),
}

fn s(j: &Json) -> Result<String, PulError> {
    j.as_str().map(str::to_string).ok_or_else(|| PulError::Malformed(format!("a string expected: {}", j.to_text())))
}

fn get<'a>(j: &'a Json, key: &str) -> Result<&'a Json, PulError> {
    j.get(key).ok_or_else(|| PulError::Malformed(format!("no {key}")))
}

fn arr<'a>(j: &'a Json, key: &str) -> Result<&'a [Json], PulError> {
    get(j, key)?.as_arr().ok_or_else(|| PulError::Malformed(format!("{key} is no array")))
}

fn num(j: &Json) -> Result<usize, PulError> {
    match j {
        Json::Num(n) => n.parse().map_err(|_| PulError::Malformed(format!("no index: {n}"))),
        _ => Err(PulError::Malformed(format!("a number expected: {}", j.to_text()))),
    }
}

fn boolean(j: &Json, key: &str) -> Result<bool, PulError> {
    match get(j, key)? {
        Json::Bool(b) => Ok(*b),
        other => Err(PulError::Malformed(format!("{key} {}", other.to_text()))),
    }
}

/// A node's typed properties, when it carries them (version 2).
fn typed(j: &Json, element: bool) -> Result<Option<Typed>, PulError> {
    if j.get("is-id").is_none() {
        return Ok(None);
    }
    Ok(Some(Typed { nilled: element && boolean(j, "nilled")?, is_id: boolean(j, "is-id")?, is_idrefs: boolean(j, "is-idrefs")? }))
}

/// The members TYPED writes after a node's type, in the form's order.
fn typed_members(typed: &Option<Typed>, element: bool) -> Vec<(&'static str, Json)> {
    let Some(t) = typed else { return Vec::new() };
    let mut m = Vec::new();
    if element {
        m.push(("nilled", Json::Bool(t.nilled)));
    }
    m.push(("is-id", Json::Bool(t.is_id)));
    m.push(("is-idrefs", Json::Bool(t.is_idrefs)));
    m
}

fn obj(members: Vec<(&str, Json)>) -> Json {
    Json::Obj(members.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn st(v: &str) -> Json {
    Json::Str(v.to_string())
}

impl Name {
    pub fn decode(j: &Json) -> Result<Name, PulError> {
        Ok(Name { prefix: s(get(j, "prefix")?)?, local: s(get(j, "local")?)?, uri: s(get(j, "uri")?)? })
    }

    pub fn encode(&self) -> Json {
        obj(vec![("prefix", st(&self.prefix)), ("local", st(&self.local)), ("uri", st(&self.uri))])
    }
}

impl XNode {
    pub fn decode(j: &Json) -> Result<XNode, PulError> {
        let nodes = |key| arr(j, key)?.iter().map(XNode::decode).collect::<Result<Vec<_>, _>>();
        Ok(match s(get(j, "kind")?)?.as_str() {
            "document" => XNode::Document { children: nodes("children")? },
            "element" => XNode::Element {
                name: Name::decode(get(j, "name")?)?,
                ty: s(get(j, "type")?)?,
                typed: typed(j, true)?,
                namespaces: arr(j, "namespaces")?.iter().map(|b| Ok((s(get(b, "prefix")?)?, s(get(b, "uri")?)?))).collect::<Result<_, PulError>>()?,
                attributes: nodes("attributes")?,
                children: nodes("children")?,
            },
            "attribute" => XNode::Attribute { name: Name::decode(get(j, "name")?)?, ty: s(get(j, "type")?)?, typed: typed(j, false)?, value: s(get(j, "value")?)? },
            "text" => XNode::Text(s(get(j, "value")?)?),
            "comment" => XNode::Comment(s(get(j, "value")?)?),
            "processing-instruction" => XNode::Pi { target: s(get(j, "target")?)?, value: s(get(j, "value")?)? },
            k => return Err(PulError::Malformed(format!("no node kind {k}"))),
        })
    }

    pub fn encode(&self) -> Json {
        let list = |v: &[XNode]| Json::Arr(v.iter().map(XNode::encode).collect());
        match self {
            XNode::Document { children } => obj(vec![("kind", st("document")), ("children", list(children))]),
            XNode::Element { name, ty, typed, namespaces, attributes, children } => {
                let mut m = vec![("kind", st("element")), ("name", name.encode()), ("type", st(ty))];
                m.extend(typed_members(typed, true));
                m.extend([
                    ("namespaces", Json::Arr(namespaces.iter().map(|(p, u)| obj(vec![("prefix", st(p)), ("uri", st(u))])).collect())),
                    ("attributes", list(attributes)),
                    ("children", list(children)),
                ]);
                obj(m)
            }
            XNode::Attribute { name, ty, typed, value } => {
                let mut m = vec![("kind", st("attribute")), ("name", name.encode()), ("type", st(ty))];
                m.extend(typed_members(typed, false));
                m.push(("value", st(value)));
                obj(m)
            }
            XNode::Text(v) => obj(vec![("kind", st("text")), ("value", st(v))]),
            XNode::Comment(v) => obj(vec![("kind", st("comment")), ("value", st(v))]),
            XNode::Pi { target, value } => obj(vec![("kind", st("processing-instruction")), ("target", st(target)), ("value", st(value))]),
        }
    }

    /// The canonical form of a node of this port's own parse: untyped (the
    /// parse validates nothing), each element's in-scope namespaces derived
    /// from its ancestors' declarations; version 1's, with no typed
    /// properties.
    pub fn of_xdm(node: &Node) -> XNode {
        XNode::of_xdm_with(node, false)
    }

    /// The same in version 2's form, TYPED: every element not nilled and
    /// no ID, an attribute an ID or IDREF(S) as the parse's DTD declares it
    /// (xml:id an ID whatever the DTD says).
    pub fn of_xdm_typed(node: &Node) -> XNode {
        XNode::of_xdm_with(node, true)
    }

    fn of_xdm_with(node: &Node, typed: bool) -> XNode {
        let doc = node.document();
        XNode::of_node_ref(doc.node_ref(node.document_order()), typed)
    }

    /// [`XNode::of_xdm`] (TYPED, [`XNode::of_xdm_typed`]) of a borrowed
    /// node: what the evaluator's bridge writes a base's tree from (cl
    /// plan-0517), a tree an evaluation built being lent, not owned.
    pub fn of_node_ref(node: NodeRef<'_>, typed: bool) -> XNode {
        XNode::of_node_ref_scoped(node, typed, &[])
    }

    /// [`XNode::of_node_ref`] of a node that is not its tree's root — an
    /// insertion's content, a child of its holder (cl plan-0573): its
    /// element's in-scope namespaces taken whole, its ancestors' bindings
    /// among them, as cl pul-wire's NODE-JSON writes every element's.
    pub fn of_node_ref_in_scope(node: NodeRef<'_>, typed: bool) -> XNode {
        let scope = match node.parent() {
            Some(p) if p.kind() == NodeKind::Element => in_scope_of(p),
            _ => Vec::new(),
        };
        XNode::of_node_ref_scoped(node, typed, &scope)
    }

    fn of_node_ref_scoped(node: NodeRef<'_>, typed: bool, scope: &[(String, String)]) -> XNode {
        let element_typed = typed.then(Typed::default);
        let attribute_typed = |a: &NodeRef<'_>| {
            // the DTD type the parse recorded; an attribute named xml:id an
            // ID by its name whatever built it (cl plan-0534: a copy's, which
            // XQUF 3.0 §5.6 makes `true if the qualified name of the attribute
            // node is xml:id'; cl decision 732)
            typed.then(|| {
                let ty = a.attr_type();
                let xml_id = a.name().is_some_and(|q| &*q.local == "id" && q.namespace.as_deref() == Some(crate::plan::XML_NS));
                Typed { nilled: false, is_id: xml_id || matches!(ty, Some(AttrType::Id)), is_idrefs: matches!(ty, Some(AttrType::IdRef | AttrType::IdRefs)) }
            })
        };
        fn walk(n: NodeRef<'_>, scope: &[(String, String)], t: (Option<Typed>, &dyn Fn(&NodeRef<'_>) -> Option<Typed>)) -> XNode {
            let name = |n: &NodeRef<'_>| {
                let q = n.name().expect("a named node");
                Name {
                    prefix: q.prefix.as_deref().unwrap_or("").to_string(),
                    local: q.local.to_string(),
                    uri: q.namespace.as_deref().unwrap_or("").to_string(),
                }
            };
            match n.kind() {
                NodeKind::Document => XNode::Document { children: n.children().map(|c| walk(c, scope, t)).collect() },
                NodeKind::Element => {
                    let inner = element_scope(n, scope);
                    let nm = name(&n);
                    let mut namespaces = inner.clone();
                    namespaces.sort();
                    let mut attributes: Vec<XNode> =
                        n.attributes().map(|a| XNode::Attribute { name: name(&a), ty: format!("Q{{{XS}}}untypedAtomic"), typed: (t.1)(&a), value: a.string_value() }).collect();
                    sort_attributes(&mut attributes);
                    // cl plan-0573: xs:anyType for an element an XQuery
                    // constructor made under `construction preserve' (XQuery
                    // 3.1 §3.9.1.1), else xs:untyped
                    let ty = if n.is_any_type() { format!("Q{{{XS}}}anyType") } else { format!("Q{{{XS}}}untyped") };
                    XNode::Element { name: nm, ty, typed: t.0, namespaces, attributes, children: n.children().map(|c| walk(c, &inner, t)).collect() }
                }
                NodeKind::Attribute => XNode::Attribute { name: name(&n), ty: format!("Q{{{XS}}}untypedAtomic"), typed: (t.1)(&n), value: n.string_value() },
                NodeKind::Text => XNode::Text(n.string_value()),
                NodeKind::Comment => XNode::Comment(n.string_value()),
                NodeKind::ProcessingInstruction => XNode::Pi { target: name(&n).local, value: n.string_value() },
                NodeKind::Namespace => XNode::Text(String::new()),
            }
        }
        walk(node, scope, (element_typed, &attribute_typed))
    }
}

/// The in-scope namespaces of element N whose parent's are SCOPE (xml left
/// out): SCOPE, N's declarations over it (an undeclaration removing its
/// prefix), and the binding N's own NAME implies (XDM 3.1 §6.2) over both —
/// its prefix bound to its namespace, or for an unprefixed name in no
/// namespace the default namespace removed — so a built tree whose element
/// holds no declaration for its own name (a copy, a construction) reads as
/// the XDM instance it is (cl plan-0573; until it an inherited default
/// stood over the name's).
fn element_scope(n: NodeRef<'_>, scope: &[(String, String)]) -> Vec<(String, String)> {
    let mut inner: Vec<(String, String)> = scope.to_vec();
    for (p, u) in n.namespace_declarations() {
        inner.retain(|(q, _)| q != &**p);
        if !u.is_empty() || !p.is_empty() {
            inner.push((p.to_string(), u.to_string()));
        }
    }
    if let Some(q) = n.name() {
        let prefix = q.prefix.as_deref().unwrap_or("");
        match q.namespace.as_deref().filter(|u| !u.is_empty()) {
            Some(uri) => {
                inner.retain(|(p, _)| p != prefix);
                inner.push((prefix.to_string(), uri.to_string()));
            }
            None if prefix.is_empty() => inner.retain(|(p, _)| !p.is_empty()),
            None => {}
        }
    }
    inner
}

/// The in-scope namespaces of NODE (an element's; another node's its
/// parent's), xml left out, by [`element_scope`] from the root down: what
/// the canonical form writes and the update expressions' conflict checks
/// read (cl plan-0573).
pub fn in_scope_of(node: NodeRef<'_>) -> Vec<(String, String)> {
    let mut chain = Vec::new();
    let mut at = Some(node);
    while let Some(n) = at {
        if n.kind() == NodeKind::Element {
            chain.push(n);
        }
        at = n.parent();
    }
    let mut scope = Vec::new();
    for e in chain.into_iter().rev() {
        scope = element_scope(e, &scope);
    }
    scope.retain(|(p, u)| p != "xml" && !u.is_empty());
    scope
}

fn attr_key(a: &XNode) -> (String, String) {
    match a {
        XNode::Attribute { name, .. } => (name.uri.clone(), name.local.clone()),
        _ => (String::new(), String::new()),
    }
}

fn sort_attributes(v: &mut [XNode]) {
    v.sort_by_key(attr_key);
}

/// A target's address into the pre-update tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Address {
    pub base: usize,
    pub path: Vec<usize>,
    pub attribute: Option<Name>,
    pub node_kind: String,
}

/// One primitive, as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Primitive {
    pub order: usize,
    pub kind: String,
    pub target: Address,
    pub content: Vec<XNode>,
    /// A rename's name, a replaceValue's string, a put's URI, else null.
    pub value: Json,
    /// Version 2: a put's params (their adaptive serialization), else null.
    pub params: Option<Json>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Base {
    pub id: usize,
    pub kind: String,
    pub sha256: String,
    /// Version 2: the index of a source the receiver holds itself, or
    /// (`None') a base whose TREE the list carries.
    pub source: Option<usize>,
    pub tree: Option<XNode>,
}

/// A pending update list, as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Pul {
    /// 1 (cl plan-0433's spike) or 2 (cl plan-0443).
    pub version: u8,
    pub inherit_namespaces: bool,
    pub revalidation: String,
    /// Version 2: where insertInto puts its nodes, stated (`last').
    pub insert_into: Option<String>,
    pub bases: Vec<Base>,
    pub primitives: Vec<Primitive>,
}

impl Pul {
    pub fn decode(j: &Json) -> Result<Pul, PulError> {
        let version = match (get(j, "format")?.as_str(), get(j, "version")?.to_text().as_str()) {
            (Some("xquf-pul"), "1") => 1,
            (Some("xquf-pul"), "2") => 2,
            _ => return Err(PulError::Malformed("not a version 1 or 2 xquf-pul list".into())),
        };
        let insert_into = if version == 2 {
            match get(j, "insert-into")?.as_str() {
                Some("last") => Some("last".to_string()),
                _ => return Err(PulError::Malformed("the list does not say where insertInto puts its nodes".into())),
            }
        } else {
            None
        };
        let inherit_namespaces = match get(j, "inherit-namespaces")? {
            Json::Bool(b) => *b,
            other => return Err(PulError::Malformed(format!("inherit-namespaces {}", other.to_text()))),
        };
        let bases = arr(j, "bases")?
            .iter()
            .map(|b| {
                let (source, tree) = if version == 2 {
                    (
                        match get(b, "source")? {
                            Json::Null => None,
                            n => Some(num(n)?),
                        },
                        match get(b, "tree")? {
                            Json::Null => None,
                            n => Some(XNode::decode(n)?),
                        },
                    )
                } else {
                    (None, None)
                };
                Ok(Base { id: num(get(b, "id")?)?, kind: s(get(b, "kind")?)?, sha256: s(get(b, "sha256")?)?, source, tree })
            })
            .collect::<Result<_, PulError>>()?;
        let primitives = arr(j, "primitives")?
            .iter()
            .map(|p| {
                let t = get(p, "target")?;
                let attribute = match get(t, "attribute")? {
                    Json::Null => None,
                    a => Some(Name::decode(a)?),
                };
                Ok(Primitive {
                    order: num(get(p, "order")?)?,
                    kind: s(get(p, "kind")?)?,
                    target: Address { base: num(get(t, "base")?)?, path: arr(t, "path")?.iter().map(num).collect::<Result<_, _>>()?, attribute, node_kind: s(get(t, "node-kind")?)? },
                    content: arr(p, "content")?.iter().map(XNode::decode).collect::<Result<_, _>>()?,
                    value: get(p, "value")?.clone(),
                    params: if version == 2 { Some(get(p, "params")?.clone()) } else { None },
                })
            })
            .collect::<Result<_, PulError>>()?;
        Ok(Pul { version, inherit_namespaces, revalidation: s(get(j, "revalidation")?)?, insert_into, bases, primitives })
    }

    pub fn encode(&self) -> Json {
        let v2 = self.version == 2;
        let mut head = vec![
            ("format", st("xquf-pul")),
            ("version", Json::Num(self.version.to_string())),
            ("inherit-namespaces", Json::Bool(self.inherit_namespaces)),
            ("revalidation", st(&self.revalidation)),
        ];
        if let Some(i) = &self.insert_into {
            head.push(("insert-into", st(i)));
        }
        let base = |b: &Base| {
            let mut m = vec![("id", Json::Num(b.id.to_string())), ("kind", st(&b.kind)), ("sha256", st(&b.sha256))];
            if v2 {
                m.push(("source", b.source.map_or(Json::Null, |i| Json::Num(i.to_string()))));
                m.push(("tree", b.tree.as_ref().map_or(Json::Null, XNode::encode)));
            }
            obj(m)
        };
        head.push(("bases", Json::Arr(self.bases.iter().map(base).collect())));
        obj([
            head,
            vec![(
                "primitives",
                Json::Arr(
                    self.primitives
                        .iter()
                        .map(|p| {
                            let mut m = vec![
                                ("order", Json::Num(p.order.to_string())),
                                ("kind", st(&p.kind)),
                                (
                                    "target",
                                    obj(vec![
                                        ("base", Json::Num(p.target.base.to_string())),
                                        ("path", Json::Arr(p.target.path.iter().map(|i| Json::Num(i.to_string())).collect())),
                                        ("attribute", p.target.attribute.as_ref().map_or(Json::Null, Name::encode)),
                                        ("node-kind", st(&p.target.node_kind)),
                                    ]),
                                ),
                                ("content", Json::Arr(p.content.iter().map(XNode::encode).collect())),
                                ("value", p.value.clone()),
                            ];
                            if let Some(params) = &p.params {
                                m.push(("params", params.clone()));
                            }
                            obj(m)
                        })
                        .collect(),
                ),
            )],
        ]
        .concat())
    }
}

/// What a list's AFTER (cl pul-wire CAPTURE-PUL) says applying it raised:
/// nothing, the engine's error CODE, or — marked `"scraped":true' (cl
/// plan-0563; the export's version 4, cl plan-0536, decision 946) — the
/// MESSAGE of a condition that carried no code, which is never compared
/// with a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterError<'a> {
    None,
    Code(&'a str),
    Message(&'a str),
}

impl<'a> AfterError<'a> {
    /// Whether a receiver that raised CODE (None for nothing) raised what
    /// the AFTER says: a code by its name, nothing by nothing, a message by
    /// no code at all.
    pub fn matches(&self, code: Option<&str>) -> bool {
        match (self, code) {
            (AfterError::None, None) => true,
            (AfterError::Code(w), Some(c)) => *w == c,
            _ => false,
        }
    }
}

/// AFTER's error, read with its mark (cl plan-0536, decision 946).
pub fn after_error(after: &Json) -> AfterError<'_> {
    match after.get("error").and_then(Json::as_str) {
        None => AfterError::None,
        Some(m) if matches!(after.get("scraped"), Some(Json::Bool(true))) => AfterError::Message(m),
        Some(c) => AfterError::Code(c),
    }
}

/// The canonical text of a tree: what a base's digest is taken of and a
/// result is compared in.
pub fn canonical_text(node: &XNode) -> String {
    node.encode().to_text()
}

// THE ARENA the receiver edits: every node of every base given an id
// before the first edit, so a target keeps its identity while the groups
// move its siblings (XQUF 3.0 §8.2.3 applies by groups, not list order).
//
// An element's namespaces are held as cl's piece tree holds them (cl
// plan-0444): the DECLARATIONS it carries, its in-scope namespaces derived
// from each ancestor-or-self's declarations and the binding its NAME
// implies (XDM 3.1 §6.2), outermost first — so a binding a renamed name
// implies reaches the element's descendants and the old name's stays,
// declared (cl plan-0456), and a declaration an insertAttributes makes
// reaches them too. A scope ROOT takes nothing from its ancestors (cl
// DOM::PD-ISOLATE-NAMESPACE-SCOPE: inherit-namespaces false).

#[derive(Clone, Debug)]
enum Data {
    Document,
    Element { name: Name, ty: String, typed: Option<Typed>, decls: Vec<(String, String)>, scope_root: bool },
    Attribute { name: Name, ty: String, typed: Option<Typed>, value: String },
    Text(String),
    Comment(String),
    Pi { target: String, value: String },
}

#[derive(Clone, Debug)]
struct Slot {
    data: Data,
    parent: Option<usize>,
    children: Vec<usize>,
    attributes: Vec<usize>,
    /// Removed by an earlier primitive (a replaced or deleted node): cl's
    /// retired handle, which every later primitive leaves alone.
    removed: bool,
}

#[derive(Default)]
struct Arena {
    slots: Vec<Slot>,
    /// The nodes upd:removeType marked for revalidation, each the topmost
    /// ancestor of a node it was applied to (XQUF 3.0 §8.2.5), once each.
    marks: Vec<usize>,
}

const UNTYPED: &str = "Q{http://www.w3.org/2001/XMLSchema}untyped";
const UNTYPED_ATOMIC: &str = "Q{http://www.w3.org/2001/XMLSchema}untypedAtomic";
const ANY_TYPE: &str = "Q{http://www.w3.org/2001/XMLSchema}anyType";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// SCOPE with PREFIX bound to URI.
fn bind(scope: &mut Vec<(String, String)>, prefix: &str, uri: &str) {
    match scope.iter_mut().find(|(p, _)| p == prefix) {
        Some(b) => b.1 = uri.to_string(),
        None => scope.push((prefix.to_string(), uri.to_string())),
    }
}

/// The binding an element's NAME implies where its declarations give
/// SCOPE: its own prefix's, or — a name in no namespace under a default
/// one — the default's undeclaration, ("", "").
fn implied(name: &Name, scope: &[(String, String)]) -> Option<(String, String)> {
    if !name.uri.is_empty() {
        Some((name.prefix.clone(), name.uri.clone()))
    } else if name.prefix.is_empty() && scope.iter().any(|(p, u)| p.is_empty() && !u.is_empty()) {
        Some((String::new(), String::new()))
    } else {
        None
    }
}

fn is_xml_id(name: &Name) -> bool {
    name.local == "id" && name.uri == XML_NS
}

/// An attribute's is-id once a typing rule has reset it — removeType, a
/// rename, setToUntyped: false, but true for an attribute named xml:id (XDM 3.1:
/// `The is-id property is always true for attributes named xml:id' — the
/// CL engine's one judgment since cl plan-0456, decision 732, read as
/// governing XQUF 3.0 §8.2.5's removeType and §8.1.11's rename; cl
/// plan-0456 R2 keeps the reading open). So a rename to xml:id, an
/// xml:id's value replaced and setToUntyped all leave it an ID.
fn id_by_name(name: &Name) -> bool {
    is_xml_id(name)
}

impl Arena {
    /// N, made a node under PARENT whose scope is INHERITED: an element
    /// declares each binding of its namespaces that INHERITED does not give
    /// it, its own name's included — a parse, a construction and a copy
    /// alike, so a rename keeps every binding the element held (XQUF 3.0
    /// §8.1.11 adds the new name's and removes only the empty prefix's;
    /// XQUF 3.0 §5.6: a preserving copy retains all its in-scope
    /// namespaces). Until cl plan-0456 (decision 733) a constructed or
    /// copied tree held its name's binding by the name alone, as cl's
    /// engine did, so a rename took it away (cl plan-0444 F2).
    fn add(&mut self, n: &XNode, parent: Option<usize>, inherited: &[(String, String)]) -> usize {
        let id = self.slots.len();
        let mut chain = inherited.to_vec();
        let data = match n {
            XNode::Document { .. } => Data::Document,
            XNode::Element { name, ty, typed, namespaces, .. } => {
                let own = implied(name, inherited);
                let decls: Vec<(String, String)> = namespaces.iter().filter(|b| !inherited.contains(b)).cloned().collect();
                for (p, u) in decls.iter().chain(&own) {
                    bind(&mut chain, p, u);
                }
                Data::Element { name: name.clone(), ty: ty.clone(), typed: *typed, decls, scope_root: false }
            }
            XNode::Attribute { name, ty, typed, value } => Data::Attribute { name: name.clone(), ty: ty.clone(), typed: *typed, value: value.clone() },
            XNode::Text(v) => Data::Text(v.clone()),
            XNode::Comment(v) => Data::Comment(v.clone()),
            XNode::Pi { target, value } => Data::Pi { target: target.clone(), value: value.clone() },
        };
        self.slots.push(Slot { data, parent, children: Vec::new(), attributes: Vec::new(), removed: false });
        if let XNode::Document { children } | XNode::Element { children, .. } = n {
            if let XNode::Element { attributes, .. } = n {
                for a in attributes {
                    let a = self.add(a, Some(id), &chain);
                    self.slots[id].attributes.push(a);
                }
            }
            for c in children {
                let c = self.add(c, Some(id), &chain);
                self.slots[id].children.push(c);
            }
        }
        id
    }

    /// The bindings in scope at ID: an element's ancestors-or-self's
    /// declarations and names, outermost first; another node's parent's.
    fn chain(&self, id: usize) -> Vec<(String, String)> {
        let s = &self.slots[id];
        match &s.data {
            Data::Element { name, decls, scope_root, .. } => {
                let mut c = match (scope_root, s.parent) {
                    (false, Some(p)) => self.chain(p),
                    _ => Vec::new(),
                };
                for (p, u) in decls {
                    bind(&mut c, p, u);
                }
                if let Some((p, u)) = implied(name, &c) {
                    bind(&mut c, &p, &u);
                }
                c
            }
            Data::Document => Vec::new(),
            _ => s.parent.map(|p| self.chain(p)).unwrap_or_default(),
        }
    }

    /// ID's in-scope namespaces (an element's), sorted by prefix.
    fn in_scope(&self, id: usize) -> Vec<(String, String)> {
        let mut c = self.chain(id);
        c.sort();
        c
    }

    fn node(&self, id: usize) -> XNode {
        let s = &self.slots[id];
        match &s.data {
            Data::Document => XNode::Document { children: s.children.iter().map(|&c| self.node(c)).collect() },
            Data::Element { name, ty, typed, .. } => {
                let mut attributes: Vec<XNode> = s.attributes.iter().map(|&a| self.node(a)).collect();
                sort_attributes(&mut attributes);
                XNode::Element { name: name.clone(), ty: ty.clone(), typed: *typed, namespaces: self.in_scope(id), attributes, children: s.children.iter().map(|&c| self.node(c)).collect() }
            }
            Data::Attribute { name, ty, typed, value } => XNode::Attribute { name: name.clone(), ty: ty.clone(), typed: *typed, value: value.clone() },
            Data::Text(v) => XNode::Text(v.clone()),
            Data::Comment(v) => XNode::Comment(v.clone()),
            Data::Pi { target, value } => XNode::Pi { target: target.clone(), value: value.clone() },
        }
    }

    fn kind(&self, id: usize) -> &'static str {
        match self.slots[id].data {
            Data::Document => "document",
            Data::Element { .. } => "element",
            Data::Attribute { .. } => "attribute",
            Data::Text(_) => "text",
            Data::Comment(_) => "comment",
            Data::Pi { .. } => "processing-instruction",
        }
    }

    fn name(&self, id: usize) -> Option<&Name> {
        match &self.slots[id].data {
            Data::Element { name, .. } | Data::Attribute { name, .. } => Some(name),
            _ => None,
        }
    }

    fn resolve(&self, root: usize, a: &Address) -> Result<usize, PulError> {
        let bad = || PulError::Address(format!("base {} path {:?} attribute {:?}: no {}", a.base, a.path, a.attribute, a.node_kind));
        let mut id = root;
        for &i in &a.path {
            id = *self.slots[id].children.get(i).ok_or_else(bad)?;
        }
        if let Some(n) = &a.attribute {
            id = *self.slots[id]
                .attributes
                .iter()
                .find(|&&x| matches!(&self.slots[x].data, Data::Attribute { name, .. } if name.local == n.local && name.uri == n.uri))
                .ok_or_else(bad)?;
        }
        if self.kind(id) != a.node_kind {
            return Err(bad());
        }
        Ok(id)
    }

    fn is_untyped_element(&self, id: usize) -> bool {
        matches!(&self.slots[id].data, Data::Element { ty, .. } if ty == UNTYPED)
    }

    /// upd:setToUntyped (XQUF 3.0 §8.2.6) of ID and its descendants: an
    /// element xs:untyped, its nilled, is-id and is-idrefs false; an
    /// attribute xs:untypedAtomic, its is-idrefs false, and `is-id is set
    /// to false if the attribute name is not xml:id' (an xml:id an ID by its
    /// name: [`id_by_name`]).
    fn set_to_untyped(&mut self, id: usize) {
        match &mut self.slots[id].data {
            Data::Element { ty, typed, .. } => {
                *ty = UNTYPED.into();
                if let Some(t) = typed {
                    *t = Typed::default();
                }
            }
            Data::Attribute { ty, typed, name, .. } => {
                *ty = UNTYPED_ATOMIC.into();
                if let Some(t) = typed {
                    *t = Typed { nilled: false, is_id: id_by_name(name), is_idrefs: false };
                }
            }
            _ => {}
        }
        let below: Vec<usize> = self.slots[id].attributes.iter().chain(&self.slots[id].children).copied().collect();
        for c in below {
            self.set_to_untyped(c);
        }
    }

    /// upd:removeType (XQUF 3.0 §8.2.5) of ID and its element ancestors:
    /// an element not xs:untyped becomes xs:anyType, `nilled, is-id, and
    /// is-idrefs are set to false'; an attribute `type-name is set to
    /// xs:untypedAtomic … is-id and is-idrefs are set to false' — but an
    /// xml:id, an ID by its name ([`id_by_name`]). `The topmost ancestor of
    /// $N is marked for revalidation' (cl plan-0500): into MARKS, for an
    /// element or attribute, the nodes upd:removeType is applied to.
    fn remove_type(&mut self, id: usize) {
        let mut top = id;
        while let Some(p) = self.slots[top].parent {
            top = p;
        }
        if matches!(self.slots[id].data, Data::Element { .. } | Data::Attribute { .. }) && !self.marks.contains(&top) {
            self.marks.push(top);
        }
        let mut at = Some(id);
        while let Some(n) = at {
            match &mut self.slots[n].data {
                Data::Element { ty, typed, .. } => {
                    if ty != UNTYPED {
                        *ty = ANY_TYPE.into();
                    }
                    if let Some(t) = typed {
                        *t = Typed::default();
                    }
                }
                Data::Attribute { ty, typed, name, .. } => {
                    *ty = UNTYPED_ATOMIC.into();
                    if let Some(t) = typed {
                        *t = Typed { is_id: id_by_name(name), ..Typed::default() };
                    }
                }
                _ => return,
            }
            at = self.slots[n].parent;
        }
    }

    /// PREFIX made to resolve to URI on ELEMENT (cl DOM::%PD-BIND-NAMESPACE):
    /// nothing when it does already (the xml prefix always does), else a
    /// declaration on ELEMENT — not one replacing a declaration ELEMENT
    /// carries for PREFIX (the first stands).
    fn bind_namespace(&mut self, element: usize, prefix: &str, uri: &str) {
        let now = self.chain(element).into_iter().find(|(p, _)| p == prefix).map(|(_, u)| u).unwrap_or_default();
        if now == uri || prefix == "xml" {
            return;
        }
        if let Data::Element { decls, .. } = &mut self.slots[element].data {
            if !decls.iter().any(|(p, _)| p == prefix) {
                decls.push((prefix.to_string(), uri.to_string()));
            }
        }
    }

    /// ELEMENT made a scope root declaring BINDINGS (cl
    /// DOM::PD-ISOLATE-NAMESPACE-SCOPE): its declarations stand, BINDINGS
    /// added for every prefix they do not declare.
    fn isolate(&mut self, element: usize, bindings: &[(String, String)]) {
        if let Data::Element { decls, scope_root, .. } = &mut self.slots[element].data {
            for (p, u) in bindings {
                if !decls.iter().any(|(q, _)| q == p) {
                    decls.push((p.clone(), u.clone()));
                }
            }
            *scope_root = true;
        }
    }

    /// CONTENT's copies made children of PARENT at INDEX, with the effects
    /// XQUF 3.0 §8.1.1 states (and §8.1.2 – §8.1.5, §8.1.8 for a node
    /// replaced, of REPLACED kind): setToUntyped under an untyped parent;
    /// removeType of an element parent when a content node — or the
    /// replaced node — is an element or text; the parent's bindings
    /// inherited, or under inherit-namespaces false each copy keeping the
    /// scope it had (cl XQ::INSERTED-UNDER).
    fn insert_children(&mut self, parent: usize, index: usize, content: &[XNode], inherit: bool, replaced: Option<&str>) {
        let scope = if inherit { self.chain(parent) } else { Vec::new() };
        let ids: Vec<usize> = content.iter().map(|c| self.add(c, Some(parent), &scope)).collect();
        if !inherit {
            for (&id, c) in ids.iter().zip(content) {
                if let XNode::Element { namespaces, .. } = c {
                    self.isolate(id, namespaces);
                }
            }
        }
        let at = index.min(self.slots[parent].children.len());
        self.slots[parent].children.splice(at..at, ids.iter().copied());
        if self.is_untyped_element(parent) {
            for &c in &ids {
                self.set_to_untyped(c);
            }
        }
        if self.kind(parent) == "element" && (matches!(replaced, Some("element" | "text")) || ids.iter().any(|&c| matches!(self.kind(c), "element" | "text"))) {
            self.remove_type(parent);
        }
    }

    /// upd:insertAttributes (XQUF 3.0 §8.1.6): CONTENT added to TARGET,
    /// types and all, each prefixed name's binding declared there;
    /// setToUntyped under an untyped TARGET; removeType of TARGET.
    fn insert_attributes(&mut self, target: usize, content: &[XNode]) {
        let scope = self.chain(target);
        let mut added = Vec::new();
        for a in content {
            let id = self.add(a, Some(target), &scope);
            self.slots[target].attributes.push(id);
            if let XNode::Attribute { name, .. } = a {
                if !name.prefix.is_empty() {
                    self.bind_namespace(target, &name.prefix, &name.uri);
                }
            }
            added.push(id);
        }
        if self.is_untyped_element(target) {
            for id in added {
                self.set_to_untyped(id);
            }
        }
        self.remove_type(target);
    }

    /// ID out of its parent's children or attributes, and retired.
    fn detach(&mut self, id: usize) {
        if let Some(p) = self.slots[id].parent.take() {
            self.slots[p].children.retain(|&c| c != id);
            self.slots[p].attributes.retain(|&c| c != id);
        }
        self.slots[id].removed = true;
    }

    /// Adjacent text children merged, everywhere (XQUF 3.0 §8.2.3: `as a
    /// net result of the above steps'), and an empty one dropped.
    fn merge_text(&mut self, id: usize) {
        let kids = self.slots[id].children.clone();
        let mut out: Vec<usize> = Vec::new();
        for c in kids {
            if matches!(&self.slots[c].data, Data::Text(v) if v.is_empty()) {
                continue;
            }
            if let (Some(&last), Data::Text(v)) = (out.last(), self.slots[c].data.clone()) {
                if let Data::Text(prev) = &mut self.slots[last].data {
                    prev.push_str(&v);
                    continue;
                }
            }
            out.push(c);
            self.merge_text(c);
        }
        self.slots[id].children = out;
    }
}

/// XQUF 3.0 §8.2.3's groups, in order; the puts are `the final step'.
const GROUPS: &[&[&str]] = &[
    &["insertInto", "insertAttributes", "replaceValue", "rename"],
    &["insertBefore", "insertAfter", "insertIntoAsFirst", "insertIntoAsLast"],
    &["replaceNode"],
    &["replaceElementContent"],
    &["delete"],
];

/// XQUF 3.0 §8.1's twelve primitives.
const KINDS: &[&str] = &[
    "insertBefore",
    "insertAfter",
    "insertInto",
    "insertIntoAsFirst",
    "insertIntoAsLast",
    "insertAttributes",
    "delete",
    "replaceNode",
    "replaceValue",
    "replaceElementContent",
    "rename",
    "put",
];

/// A put the receiver staged (XQUF 3.0 §8.1.12): the text its node
/// serializes to and the URI the host is to store it at — written by the
/// host, and only when the whole list has applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Put {
    pub uri: String,
    pub text: String,
}

/// The cause a put is refused for where the host granted no storage (cl
/// plan-0433 F3: on a device, storage is a capability granted, never a
/// default).
pub const PUT_UNGRANTED: &str = "xquf-put-ungranted";

/// Apply PUL to ROOTS with no storage granted: a list holding a put is
/// refused ([`PulError::Ungranted`]). See [`apply_granted`].
pub fn apply(pul: &Pul, roots: &mut [XNode], digest: &dyn Fn(&[u8]) -> String) -> Result<(), PulError> {
    apply_granted(pul, roots, digest, None).map(|_| ())
}

/// Apply PUL to ROOTS (the receiver's own bases, in the list's order),
/// DIGEST the host's SHA-256 (hex), GRANT the host's storage: None, none
/// (a put is refused before the first edit); Some, the URIs it admits (a
/// put to another is FODC0016, as cl's door raises it). ALL OR NOTHING
/// (XQUF 3.0 §8.2.3: `if upd:applyUpdates raises an error, the resulting
/// XDM instance reflects no changes'): the edits reach ROOTS only once
/// every primitive has applied and every put is serialized, so on any
/// error ROOTS are as they were; the puts come back staged, for the host
/// to write.
pub fn apply_granted(pul: &Pul, roots: &mut [XNode], digest: &dyn Fn(&[u8]) -> String, grant: Option<&dyn Fn(&str) -> bool>) -> Result<Vec<Put>, PulError> {
    apply_limited(pul, roots, digest, grant, None)
}

/// The nodes X is: itself, its attributes and its descendants.
fn nodes_in(x: &XNode) -> usize {
    match x {
        XNode::Document { children } => 1 + children.iter().map(nodes_in).sum::<usize>(),
        XNode::Element { attributes, children, .. } => 1 + attributes.len() + children.iter().map(nodes_in).sum::<usize>(),
        _ => 1,
    }
}

/// A list's SIZE, what the host's limit is held to: its primitives and
/// every node their content carries.
pub fn list_size(pul: &Pul) -> usize {
    pul.primitives.iter().map(|p| 1 + p.content.iter().map(nodes_in).sum::<usize>()).sum()
}

/// [`apply_granted`] under the host's LIMIT on the list's [`list_size`]
/// (cl plan-0445, decision 717(c); cl plan-0433 F3 C4): a list past it is
/// refused before anything else is read or edited, XPDY0130 led by its
/// name, `quota-update-list' (XQUF 3.0 §8.2.3's note puts resource limits
/// beyond its scope; the code is XPath 3.1 §2.3.1's). None, no limit.
pub fn apply_limited(pul: &Pul, roots: &mut [XNode], digest: &dyn Fn(&[u8]) -> String, grant: Option<&dyn Fn(&str) -> bool>, limit: Option<usize>) -> Result<Vec<Put>, PulError> {
    apply_held(pul, roots, digest, grant, limit, "skip", false).map(|a| a.puts)
}

/// The cause a strict or lax list is refused for on the device (cl
/// plan-0529, decision 865): what it owes revalidation (XQUF 3.0 §8.2.4)
/// only CL can do, and the device has no channel to CL — until the scene
/// runtime's sync carries [`owed_form`] and CL's answer.
pub const OWED_UNRECEIVED: &str = "xquf-owed-unreceived";

/// XQUF 3.0 §3.1's revalidation modes.
pub const MODES: &[&str] = &["skip", "strict", "lax"];

/// What [`apply_in_mode`] hands back once a list has applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    /// The puts, staged for the host to write.
    pub puts: Vec<Put>,
    /// The mode the list was applied in.
    pub mode: String,
    /// The bases (their ids, in the list's order) whose tree holds a node
    /// upd:removeType marked for revalidation (XQUF 3.0 §8.2.5): what is
    /// owed upd:revalidate in MODE (XQUF 3.0 §8.2.4), which this receiver
    /// does not do — the host has it done by CL. Empty under skip, which
    /// `performs no action'.
    pub owed: Vec<usize>,
}

/// [`apply_limited`] HANDED MODE, the mode the host was told the list was
/// applied in (the export's; cl plan-0500, decision 813): a list whose own
/// mode is not MODE, or is none of [`MODES`], is refused before anything is
/// edited. A strict or lax list then applies as a skip list does, its
/// after-document NOT revalidated: [`Applied::owed`] names what is. The door
/// of a host holding a channel to CL (the harness's round trip, the oracle
/// path); the device's are [`apply_limited`]'s.
pub fn apply_in_mode(pul: &Pul, roots: &mut [XNode], digest: &dyn Fn(&[u8]) -> String, grant: Option<&dyn Fn(&str) -> bool>, limit: Option<usize>, mode: &str) -> Result<Applied, PulError> {
    apply_held(pul, roots, digest, grant, limit, mode, true)
}

/// [`apply_in_mode`], CHANNEL whether the host has one to CL: without it a
/// strict or lax list is refused [`OWED_UNRECEIVED`] after the host's quota
/// and before its digests are read, whatever MODE is.
fn apply_held(pul: &Pul, roots: &mut [XNode], digest: &dyn Fn(&[u8]) -> String, grant: Option<&dyn Fn(&str) -> bool>, limit: Option<usize>, mode: &str, channel: bool) -> Result<Applied, PulError> {
    if let Some(limit) = limit {
        let size = list_size(pul);
        if size > limit {
            return Err(PulError::Code(crate::ctx::QUOTA_CODE, format!("{}: a list of size {size} (primitives and their content's nodes), over the limit of {limit}", crate::ctx::QUOTA_UPDATE_LIST)));
        }
    }
    if !channel && pul.revalidation != "skip" && MODES.contains(&pul.revalidation.as_str()) {
        return Err(PulError::NotReceived(format!("{OWED_UNRECEIVED}: a {} list owes revalidation (XQUF 3.0 §8.2.4), and the device has no channel to CL", pul.revalidation)));
    }
    if !MODES.contains(&pul.revalidation.as_str()) || pul.revalidation != mode {
        return Err(PulError::Revalidation(format!("{}, handed {mode}", pul.revalidation)));
    }
    for b in &pul.bases {
        let root = roots.get(b.id).ok_or(PulError::Base(b.id))?;
        if digest(canonical_text(root).as_bytes()) != b.sha256 {
            return Err(PulError::Base(b.id));
        }
    }
    let mut arena = Arena::default();
    let tops: Vec<usize> = roots.iter().map(|r| arena.add(r, None, &[])).collect();
    let mut targets = Vec::new();
    let mut renames = Vec::new();
    for p in &pul.primitives {
        if !KINDS.contains(&p.kind.as_str()) {
            return Err(PulError::Malformed(format!("no primitive kind {}", p.kind)));
        }
        renames.push(if p.kind == "rename" { Some(Name::decode(&p.value)?) } else { None });
        let root = *tops.get(p.target.base).ok_or(PulError::Base(p.target.base))?;
        targets.push(arena.resolve(root, &p.target)?);
    }
    if grant.is_none() && pul.primitives.iter().any(|p| p.kind == "put") {
        return Err(PulError::Ungranted(format!("{PUT_UNGRANTED}: fn:put, and the host has granted no storage")));
    }
    compatibility_check(pul, &targets, &renames, &arena)?;
    check_final_attributes(pul, &targets, &renames, &arena)?;
    // each target's parent before the first edit (cl XQ::PRIMITIVE-PLACE)
    let parents: Vec<Option<usize>> = targets.iter().map(|&t| arena.slots[t].parent).collect();
    if !pul.inherit_namespaces {
        withhold_new_bindings(pul, &targets, &renames, &mut arena);
    }
    for group in GROUPS {
        for (k, ((p, &t), &parent)) in pul.primitives.iter().zip(&targets).zip(&parents).enumerate() {
            if !group.contains(&p.kind.as_str()) || arena.slots[t].removed {
                continue;
            }
            apply_primitive(&mut arena, p, t, parent, renames[k].as_ref(), pul.inherit_namespaces)?;
        }
    }
    for &top in &tops {
        arena.merge_text(top);
    }
    // `As the final step, all upd:put primitives on $pul are applied':
    // each admitted and serialized here, none written unless all are
    let mut puts = Vec::new();
    for (p, &t) in pul.primitives.iter().zip(&targets) {
        if p.kind != "put" {
            continue;
        }
        let uri = p.value.as_str().ok_or_else(|| PulError::Malformed("a put's value is no URI".into()))?;
        if !grant.is_some_and(|g| g(uri)) {
            return Err(PulError::Code("FODC0016", format!("fn:put: the host does not admit {uri}")));
        }
        puts.push(Put { uri: uri.to_string(), text: serialize(&arena, t, p.params.as_ref().unwrap_or(&Json::Null))? });
    }
    for (r, &top) in roots.iter_mut().zip(&tops) {
        *r = arena.node(top);
    }
    let owed = if mode == "skip" { Vec::new() } else { pul.bases.iter().filter(|b| tops.get(b.id).is_some_and(|t| arena.marks.contains(t))).map(|b| b.id).collect() };
    Ok(Applied { puts, mode: mode.to_string(), owed })
}

/// The handover's form (cl plan-0522, decision 853): what a strict or lax
/// list owes revalidation, for the host to have CL do it; and CL's answer's.
/// Forms of their own, each version 1: the export is not changed and carries
/// no schema (decision 861), so the schemas are the CL host's.
pub const OWED_FORMAT: &str = "xquf-owed";
pub const REVALIDATED_FORMAT: &str = "xquf-revalidated";

/// The codes upd:revalidate raises (XQUF 3.0 §8.2.4, the validate
/// expression's): an invalid tree (XQDY0027), and strict with no top-level
/// declaration for the root (XQDY0084).
pub const REVALIDATION_CODES: &[&str] = &["XQDY0027", "XQDY0084"];

/// APPLIED's owed bases handed to CL (cl plan-0522, decision 853): the mode
/// and each owed base's tree in ROOTS, as the list left it — the export's
/// canonical form, upd:removeType's annotations included. None when nothing
/// is owed (skip `performs no action', XQUF 3.0 §8.2.4).
pub fn owed_form(applied: &Applied, roots: &[XNode]) -> Option<Json> {
    if applied.owed.is_empty() {
        return None;
    }
    let owed = applied.owed.iter().map(|&id| obj(vec![("id", Json::Num(id.to_string())), ("tree", roots[id].encode())])).collect();
    Some(obj(vec![("format", st(OWED_FORMAT)), ("version", Json::Num("1".into())), ("mode", st(&applied.mode)), ("owed", Json::Arr(owed))]))
}

/// CL's ANSWER to an [`owed_form`] taken into ROOTS, BEFORE the roots as
/// they were before the list applied (cl plan-0522, decision 853). No
/// error: each owed base's tree is the revalidated one. An error: the list
/// is undone, ROOTS put back to BEFORE (XQUF 3.0 §8.2.3: `if
/// upd:applyUpdates raises an error, the resulting XDM instance reflects no
/// changes'), and its code raised. An answer of another form, an error no
/// revalidation raises, or trees that are not the owed bases' is Malformed,
/// ROOTS as they were.
pub fn receive_revalidated(answer: &Json, applied: &Applied, roots: &mut [XNode], before: &[XNode]) -> Result<(), PulError> {
    if get(answer, "format")?.as_str() != Some(REVALIDATED_FORMAT) || get(answer, "version")?.to_text() != "1" {
        return Err(PulError::Malformed(format!("not a version 1 {REVALIDATED_FORMAT} answer")));
    }
    if before.len() != roots.len() {
        return Err(PulError::Malformed(format!("{} roots before the list, {} after", before.len(), roots.len())));
    }
    if let Some(c) = get(answer, "error")?.as_str() {
        let code = REVALIDATION_CODES.iter().find(|k| **k == c).ok_or_else(|| PulError::Malformed(format!("an answer's error {c} is none upd:revalidate raises")))?;
        roots.clone_from_slice(before);
        return Err(PulError::Code(code, format!("upd:revalidate ({}): CL's answer", applied.mode)));
    }
    let mut trees = Vec::new();
    for t in arr(answer, "trees")? {
        let id = num(get(t, "id")?)?;
        if !applied.owed.contains(&id) || trees.iter().any(|(i, _)| *i == id) {
            return Err(PulError::Malformed(format!("an answer's tree for base {id}, which is not owed once")));
        }
        trees.push((id, XNode::decode(get(t, "tree")?)?));
    }
    if trees.len() != applied.owed.len() {
        return Err(PulError::Malformed(format!("an answer of {} trees for {} owed bases", trees.len(), applied.owed.len())));
    }
    for (id, tree) in trees {
        roots[id] = tree;
    }
    Ok(())
}

/// Primitive P on its target T, PARENT T's parent before the first edit,
/// NEW a rename's name (cl XQ::APPLY-PRIMITIVE).
fn apply_primitive(arena: &mut Arena, p: &Primitive, t: usize, parent: Option<usize>, new: Option<&Name>, inherit: bool) -> Result<(), PulError> {
    let position = |a: &Arena, q: usize| a.slots[q].children.iter().position(|&c| c == t);
    let kind = arena.kind(t);
    match p.kind.as_str() {
        // §8.1.3: `in implementation-dependent positions' — the last, as
        // the list states (`insert-into')
        "insertInto" | "insertIntoAsLast" => {
            let n = arena.slots[t].children.len();
            arena.insert_children(t, n, &p.content, inherit, None);
        }
        "insertIntoAsFirst" => arena.insert_children(t, 0, &p.content, inherit, None),
        "insertBefore" | "insertAfter" => {
            if let Some(q) = parent {
                if let Some(i) = position(arena, q) {
                    let i = if p.kind == "insertAfter" { i + 1 } else { i };
                    arena.insert_children(q, i, &p.content, inherit, None);
                }
            }
        }
        "insertAttributes" => arena.insert_attributes(t, &p.content),
        // §8.1.7: `If $target is an element, attribute, or text node, and
        // $P is an element node, then upd:removeType($P) is invoked.'
        "delete" => {
            if let Some(q) = parent {
                arena.detach(t);
                if arena.kind(q) == "element" && matches!(kind, "element" | "attribute" | "text") {
                    arena.remove_type(q);
                }
            }
        }
        // §8.1.8: an attribute by attributes (upd:insertAttributes'
        // effects), any other node by nodes in its place
        "replaceNode" => {
            if let Some(q) = parent {
                if kind == "attribute" {
                    arena.detach(t);
                    arena.insert_attributes(q, &p.content);
                } else if let Some(i) = position(arena, q) {
                    arena.detach(t);
                    arena.insert_children(q, i, &p.content, inherit, Some(kind));
                }
            }
        }
        // §8.1.9: an attribute's `upd:removeType($target)'; a text node's
        // parent's; an empty text node is no node (cl DOM:PD-SET-CONTENT)
        "replaceValue" => {
            let v = p.value.as_str().ok_or_else(|| PulError::Malformed("a replaceValue's value is no string".into()))?.to_string();
            match &mut arena.slots[t].data {
                Data::Attribute { value, .. } | Data::Comment(value) | Data::Pi { value, .. } => *value = v,
                Data::Text(value) => {
                    if v.is_empty() {
                        if parent.is_some() {
                            arena.detach(t);
                        }
                    } else {
                        *value = v;
                    }
                }
                _ => return Err(PulError::Address(format!("replaceValue of a {kind}"))),
            }
            match kind {
                "attribute" => arena.remove_type(t),
                "text" => {
                    if let Some(q) = parent {
                        arena.remove_type(q);
                    }
                }
                _ => {}
            }
        }
        // §8.1.10: the children replaced; `upd:removeType($target)'
        "replaceElementContent" => {
            for c in arena.slots[t].children.clone() {
                arena.detach(c);
            }
            let scope = arena.chain(t);
            // an empty text node is no node (cl DOM:PD-REPLACE-CHILDREN)
            let ids: Vec<usize> = p.content.iter().filter(|c| !matches!(c, XNode::Text(v) if v.is_empty())).map(|c| arena.add(c, Some(t), &scope)).collect();
            arena.slots[t].children = ids;
            arena.remove_type(t);
        }
        // §8.1.11: the new name's binding declared on an element, or on an
        // attribute's parent when it has a prefix; a processing
        // instruction's target its local name; removeType of an element or
        // attribute
        "rename" => {
            let new = new.expect("decoded before the first edit").clone();
            match &mut arena.slots[t].data {
                Data::Element { name, .. } | Data::Attribute { name, .. } => *name = new.clone(),
                Data::Pi { target, .. } => *target = new.local.clone(),
                _ => {}
            }
            match kind {
                // the new name implies its binding (Arena::chain)
                "element" => {}
                "attribute" => {
                    if let (Some(q), false) = (parent, new.prefix.is_empty()) {
                        arena.bind_namespace(q, &new.prefix, &new.uri);
                    }
                }
                _ => {}
            }
            if matches!(kind, "element" | "attribute") {
                arena.remove_type(t);
            }
        }
        _ => unreachable!("the groups name no other kind"),
    }
    Ok(())
}

/// The bindings primitive P creates, (element, prefix, URI) — XQUF 3.0
/// §8.2.1: `upd:insertAttributes creates one namespace binding on the
/// $target element corresponding to the implied namespace binding of the
/// name of each attribute node in $content. upd:replaceNode creates one …
/// of each attribute node in $replacement. upd:rename creates a namespace
/// binding on $target, or on the parent (if any) of $target if $target is
/// an attribute node' (cl XQ::PRIMITIVE-IMPLIED-BINDINGS).
fn implied_bindings(p: &Primitive, t: usize, new: Option<&Name>, arena: &Arena) -> Vec<(usize, String, String)> {
    let of_attributes = |e: usize| -> Vec<(usize, String, String)> {
        p.content
            .iter()
            .filter_map(|a| match a {
                XNode::Attribute { name, .. } if !name.prefix.is_empty() => Some((e, name.prefix.clone(), name.uri.clone())),
                _ => None,
            })
            .collect()
    };
    let parent = arena.slots[t].parent;
    match (p.kind.as_str(), arena.kind(t)) {
        ("insertAttributes", _) => of_attributes(t),
        ("replaceNode", "attribute") => parent.map(of_attributes).unwrap_or_default(),
        ("rename", "element") => new.map(|n| vec![(t, n.prefix.clone(), n.uri.clone())]).unwrap_or_default(),
        ("rename", "attribute") => match (new, parent) {
            (Some(n), Some(q)) if !n.prefix.is_empty() => vec![(q, n.prefix.clone(), n.uri.clone())],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// upd:compatibilityCheck (XQUF 3.0 §8.2.1), the receiver's own, before
/// the first edit: XUDY0015, XUDY0016, XUDY0017 (a replaceValue's target or
/// a replaceElementContent's twice), XUDY0031 (two puts to one URI),
/// XUDY0024 (two primitives binding one prefix of one element to two
/// URIs).
fn compatibility_check(pul: &Pul, targets: &[usize], renames: &[Option<Name>], arena: &Arena) -> Result<(), PulError> {
    let twice = |kind: &str, key: &dyn Fn(&Primitive, usize) -> String| {
        let hit: Vec<String> = pul.primitives.iter().zip(targets).filter(|(p, _)| p.kind == kind).map(|(p, &t)| key(p, t)).collect();
        hit.iter().enumerate().any(|(i, k)| hit[..i].contains(k))
    };
    let by_target = |_: &Primitive, t: usize| t.to_string();
    for (kind, code, what) in [
        ("rename", "XUDY0015", "a node is the target of more than one rename expression"),
        ("replaceNode", "XUDY0016", "a node is the target of more than one replace expression"),
        ("replaceValue", "XUDY0017", "a node is the target of more than one replace value of expression"),
        ("replaceElementContent", "XUDY0017", "an element is the target of more than one replace value of expression"),
    ] {
        if twice(kind, &by_target) {
            return Err(PulError::Code(code, what.into()));
        }
    }
    if twice("put", &|p: &Primitive, _| p.value.to_text()) {
        return Err(PulError::Code("XUDY0031", "fn:put is called twice with one URI".into()));
    }
    let mut seen: Vec<(usize, String, String)> = Vec::new();
    for ((p, &t), new) in pul.primitives.iter().zip(targets).zip(renames) {
        for (e, prefix, uri) in implied_bindings(p, t, new.as_ref(), arena) {
            if uri.is_empty() {
                continue;
            }
            if seen.iter().any(|(f, q, v)| *f == e && *q == prefix && *v != uri) {
                return Err(PulError::Code("XUDY0024", format!("two updates bind prefix {prefix} of one element to two URIs")));
            }
            seen.push((e, prefix, uri));
        }
    }
    Ok(())
}

/// XUDY0021 for an element that would carry two attributes of one name once
/// the list is applied (XQUF 3.0 §8.2.3), judged before the first edit (cl
/// XQ::CHECK-FINAL-ATTRIBUTES): its attributes no delete, replaceNode or
/// rename targets, those inserted or replaced in, the renamed ones under
/// their new names.
fn check_final_attributes(pul: &Pul, targets: &[usize], renames: &[Option<Name>], arena: &Arena) -> Result<(), PulError> {
    let element_of = |p: &Primitive, t: usize| -> Option<usize> {
        match p.kind.as_str() {
            "insertAttributes" => Some(t),
            "rename" | "replaceNode" if arena.kind(t) == "attribute" => arena.slots[t].parent,
            _ => None,
        }
    };
    let mut elements: Vec<usize> = pul.primitives.iter().zip(targets).filter_map(|(p, &t)| element_of(p, t)).collect();
    elements.dedup();
    for e in elements {
        let mut names: Vec<(String, String)> = arena.slots[e]
            .attributes
            .iter()
            .filter(|&&a| !pul.primitives.iter().zip(targets).any(|(p, &t)| t == a && matches!(p.kind.as_str(), "delete" | "replaceNode" | "rename")))
            .filter_map(|&a| arena.name(a).map(|n| (n.uri.clone(), n.local.clone())))
            .collect();
        for ((p, &t), new) in pul.primitives.iter().zip(targets).zip(renames) {
            if element_of(p, t) != Some(e) {
                continue;
            }
            match new {
                Some(n) => names.push((n.uri.clone(), n.local.clone())),
                None => names.extend(p.content.iter().filter_map(|a| match a {
                    XNode::Attribute { name, .. } => Some((name.uri.clone(), name.local.clone())),
                    _ => None,
                })),
            }
        }
        if names.iter().enumerate().any(|(i, n)| names[..i].contains(n)) {
            return Err(PulError::Code("XUDY0021", "an element would carry two attributes of one name once the updates are applied".into()));
        }
    }
    Ok(())
}

/// Under inherit-namespaces false (XQUF 3.0 §8.2.3), the bindings the list
/// creates on an element reach none of its existing children: each child
/// element keeps the scope it has now (cl XQ::WITHHOLD-NEW-BINDINGS).
fn withhold_new_bindings(pul: &Pul, targets: &[usize], renames: &[Option<Name>], arena: &mut Arena) {
    let mut elements: Vec<usize> = Vec::new();
    for ((p, &t), new) in pul.primitives.iter().zip(targets).zip(renames) {
        for (e, _, _) in implied_bindings(p, t, new.as_ref(), arena) {
            if !elements.contains(&e) {
                elements.push(e);
            }
        }
    }
    for e in elements {
        for c in arena.slots[e].children.clone() {
            if arena.kind(c) == "element" {
                let scope = arena.in_scope(c);
                arena.isolate(c, &scope);
            }
        }
    }
}

// THE PUT'S TEXT (XQUF 3.0 §6.1: `An implementation that serializes $node
// during storage MUST use the serialization parameters'): the XML output
// method (XSLT and XQuery Serialization 3.1 §7) or the text method (§9),
// as cl's fn:serialize writes them for a put; a parameter the receiver
// does not know is refused by name, not approximated.

/// The serialization parameters a put carries: (method, omit the XML
/// declaration).
fn put_params(params: &Json) -> Result<(String, bool), PulError> {
    let mut method = "xml".to_string();
    let mut omit = true;
    let text = match params {
        Json::Null => return Ok((method, omit)),
        Json::Str(t) => t,
        other => return Err(PulError::Malformed(format!("a put's params {}", other.to_text()))),
    };
    let doc = xdm::Document::parse(text).map_err(|_| PulError::Malformed(format!("a put's params do not parse: {text}")))?;
    let root = doc.root();
    let top = root.children().into_iter().find(|c| c.kind() == NodeKind::Element).ok_or_else(|| PulError::Malformed("a put's params have no element".into()))?;
    for p in top.children().into_iter().filter(|c| c.kind() == NodeKind::Element) {
        let name = p.name().map(|q| q.local.to_string()).unwrap_or_default();
        let value = p.attributes().into_iter().find(|a| a.name().is_some_and(|q| &*q.local == "value")).map(|a| a.string_value()).unwrap_or_default();
        let yes_no = |v: &str| match v.trim() {
            "yes" | "true" | "1" => Ok(true),
            "no" | "false" | "0" => Ok(false),
            _ => Err(PulError::Code("SEPM0017", format!("serialization parameter {name}: {v} is no boolean"))),
        };
        match name.as_str() {
            "method" if matches!(value.trim(), "xml" | "text") => method = value.trim().to_string(),
            "omit-xml-declaration" => omit = yes_no(&value)?,
            "indent" => {
                yes_no(&value)?;
            }
            _ => return Err(PulError::NotYet(format!("xquf-put-params: {name} {value}"))),
        }
    }
    Ok((method, omit))
}

fn escape(s: &str, attribute: bool) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' if attribute => o.push_str("&quot;"),
            '\n' if attribute => o.push_str("&#xA;"),
            '\t' if attribute => o.push_str("&#x9;"),
            '\r' => o.push_str("&#xD;"),
            c => o.push(c),
        }
    }
    o
}

fn qname(n: &Name) -> String {
    if n.prefix.is_empty() {
        n.local.clone()
    } else {
        format!("{}:{}", n.prefix, n.local)
    }
}

impl Arena {
    fn string_value(&self, id: usize) -> String {
        match &self.slots[id].data {
            Data::Document | Data::Element { .. } => self.slots[id].children.iter().map(|&c| if matches!(self.slots[c].data, Data::Comment(_) | Data::Pi { .. }) { String::new() } else { self.string_value(c) }).collect(),
            Data::Attribute { value, .. } | Data::Text(value) | Data::Comment(value) | Data::Pi { value, .. } => value.clone(),
        }
    }

    /// ID in the XML output method, OUTER the in-scope namespaces of the
    /// element it is written inside (none at the top).
    fn write_xml(&self, id: usize, outer: &[(String, String)], o: &mut String) {
        match &self.slots[id].data {
            Data::Document => {
                for &c in &self.slots[id].children {
                    self.write_xml(c, outer, o);
                }
            }
            Data::Element { name, .. } => {
                let scope = self.in_scope(id);
                o.push('<');
                o.push_str(&qname(name));
                for (p, u) in &scope {
                    let declared = outer.iter().find(|(q, _)| q == p).map(|(_, v)| v.as_str());
                    if declared == Some(u.as_str()) || (declared.is_none() && u.is_empty()) {
                        continue;
                    }
                    o.push_str(&if p.is_empty() { " xmlns=\"".to_string() } else { format!(" xmlns:{p}=\"") });
                    o.push_str(&escape(u, true));
                    o.push('"');
                }
                for &a in &self.slots[id].attributes {
                    if let Data::Attribute { name, value, .. } = &self.slots[a].data {
                        o.push_str(&format!(" {}=\"{}\"", qname(name), escape(value, true)));
                    }
                }
                if self.slots[id].children.is_empty() {
                    o.push_str("/>");
                } else {
                    o.push('>');
                    for &c in &self.slots[id].children {
                        self.write_xml(c, &scope, o);
                    }
                    o.push_str(&format!("</{}>", qname(name)));
                }
            }
            Data::Attribute { value, .. } | Data::Text(value) => o.push_str(&escape(value, false)),
            Data::Comment(v) => o.push_str(&format!("<!--{v}-->")),
            Data::Pi { target, value } => o.push_str(&if value.is_empty() { format!("<?{target}?>") } else { format!("<?{target} {value}?>") }),
        }
    }
}

/// NODE in the XML output method, no XML declaration (cl plan-0517): what
/// the evaluator's bridge parses a Document back from once a list has
/// applied, for every later read ([`crate::update::document_of`]).
pub fn xml_text(node: &XNode) -> String {
    let mut arena = Arena::default();
    let id = arena.add(node, None, &[]);
    let mut o = String::new();
    arena.write_xml(id, &[], &mut o);
    o
}

/// The text a put stores: node ID serialized with PARAMS.
fn serialize(arena: &Arena, id: usize, params: &Json) -> Result<String, PulError> {
    let (method, omit) = put_params(params)?;
    if method == "text" {
        return Ok(arena.string_value(id));
    }
    let mut o = String::new();
    if !omit {
        o.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    }
    arena.write_xml(id, &[], &mut o);
    Ok(o)
}
