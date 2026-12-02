//! cl plan-0444 (decision 717(b); cl plan-0433 R2): the pending update
//! list's RECEIVER, src/pul.rs, held cell by cell without the export — XQUF
//! 3.0 §8.1's twelve primitives over typed trees, the checks of XQUF 3.0
//! §8.2.3 its own, ALL OR NOTHING, a put staged for a host that grants
//! storage. The export (tests/pul_export_0443.rs) holds it case by case
//! against the CL engine; these cells hold each rule alone, so a red names
//! it. In every tier since cl plan-0457 (decision 731; ADMISSION.md: the
//! receiver un-parked), the_device_contract its contract clause by clause.

use weft_xforms::hash;
use xpath_ir::json::Json;
use xpath_ir::pul::{apply, apply_granted, canonical_text, Address, Base, Name, Primitive, Pul, PulError, XNode, PUT_UNGRANTED};

fn sha256(bytes: &[u8]) -> String {
    hash::digest("SHA-256", bytes).unwrap().iter().map(|b| format!("{b:02x}")).collect()
}

/// The device's own parse of TEXT, typed (version 2's form).
fn parse(text: &str) -> XNode {
    XNode::of_xdm_typed(&xdm::Document::parse(text).expect("the input parses").root())
}

fn name(prefix: &str, local: &str, uri: &str) -> Name {
    Name { prefix: prefix.into(), local: local.into(), uri: uri.into() }
}

fn name_json(n: &Name) -> Json {
    n.encode()
}

/// A primitive of KIND on the node at PATH (and ATTRIBUTE) of base 0.
fn prim(kind: &str, path: &[usize], attribute: Option<Name>, node_kind: &str, content: Vec<XNode>, value: Json) -> Primitive {
    Primitive {
        order: 0,
        kind: kind.into(),
        target: Address { base: 0, path: path.to_vec(), attribute, node_kind: node_kind.into() },
        content,
        value,
        params: Some(Json::Null),
    }
}

/// A version 2 list over ROOT: a SOURCE (the receiver's own parse) when
/// PARSED, else a carried TREE.
fn list(root: &XNode, parsed: bool, primitives: Vec<Primitive>) -> Pul {
    let kind = match root {
        XNode::Document { .. } => "document",
        _ => "element",
    };
    let primitives = primitives.into_iter().enumerate().map(|(i, p)| Primitive { order: i, ..p }).collect();
    Pul {
        version: 2,
        inherit_namespaces: true,
        revalidation: "skip".into(),
        insert_into: Some("last".into()),
        bases: vec![Base {
            id: 0,
            kind: kind.into(),
            sha256: sha256(canonical_text(root).as_bytes()),
            source: parsed.then_some(0),
            tree: (!parsed).then(|| root.clone()),
        }],
        primitives,
    }
}

fn element(x: &XNode) -> &XNode {
    match x {
        XNode::Document { children } => children.iter().find(|c| matches!(c, XNode::Element { .. })).unwrap(),
        x => x,
    }
}

fn attribute(local: &str, value: &str) -> XNode {
    match element(&parse(&format!("<e {local}='{value}'/>"))) {
        XNode::Element { attributes, .. } => attributes[0].clone(),
        _ => unreachable!(),
    }
}

fn prefixed_attribute(prefix: &str, uri: &str, local: &str, value: &str) -> XNode {
    match element(&parse(&format!("<e xmlns:{prefix}='{uri}' {prefix}:{local}='{value}'/>"))) {
        XNode::Element { attributes, .. } => attributes[0].clone(),
        _ => unreachable!(),
    }
}

fn run(pul: &Pul, root: &XNode) -> (Result<(), PulError>, XNode) {
    let mut roots = vec![root.clone()];
    let got = apply(pul, &mut roots, &sha256);
    (got, roots.pop().unwrap())
}

/// The canonical text of ROOT as XML would read it, for the cells' eyes:
/// the namespaces of every element and its name, in order.
fn namespaces_of(x: &XNode, out: &mut Vec<String>) {
    match x {
        XNode::Document { children } => children.iter().for_each(|c| namespaces_of(c, out)),
        XNode::Element { name, namespaces, children, .. } => {
            out.push(format!("{}:{} {:?}", name.prefix, name.local, namespaces));
            children.iter().for_each(|c| namespaces_of(c, out));
        }
        _ => {}
    }
}

#[test]
fn the_twelve_primitives_apply() {
    let root = parse("<a x='1'><b>t</b><c/><?p d?><!--k--></a>");
    let cases: Vec<(Primitive, &str)> = vec![
        (prim("insertBefore", &[0, 1], None, "element", vec![element(&parse("<n/>")).clone()], Json::Null), "\"n\""),
        (prim("insertAfter", &[0, 1], None, "element", vec![element(&parse("<n/>")).clone()], Json::Null), "\"n\""),
        (prim("insertInto", &[0, 1], None, "element", vec![element(&parse("<n/>")).clone()], Json::Null), "\"n\""),
        (prim("insertIntoAsFirst", &[0], None, "element", vec![XNode::Text("first".into())], Json::Null), "first"),
        (prim("insertIntoAsLast", &[0], None, "element", vec![XNode::Text("last".into())], Json::Null), "last"),
        (prim("insertAttributes", &[0], None, "element", vec![attribute("y", "2")], Json::Null), "\"y\""),
        (prim("delete", &[0, 1], None, "element", vec![], Json::Null), ""),
        (prim("replaceNode", &[0, 1], None, "element", vec![element(&parse("<r/>")).clone()], Json::Null), "\"r\""),
        (prim("replaceValue", &[0], Some(name("", "x", "")), "attribute", vec![], Json::Str("9".into())), "\"9\""),
        (prim("replaceElementContent", &[0, 0], None, "element", vec![XNode::Text("u".into())], Json::Null), "\"u\""),
        (prim("rename", &[0, 2], None, "processing-instruction", vec![], name_json(&name("", "q", ""))), "\"q\""),
    ];
    for (p, mark) in cases {
        let kind = p.kind.clone();
        let (got, after) = run(&list(&root, true, vec![p]), &root);
        assert_eq!(got, Ok(()), "{kind}");
        assert_ne!(canonical_text(&after), canonical_text(&root), "{kind}: the tree unchanged");
        assert!(canonical_text(&after).contains(mark), "{kind}: {}", canonical_text(&after));
    }
    // the twelfth, put, staged for a host that grants its URI
    let mut roots = vec![root.clone()];
    let puts = apply_granted(&list(&root, true, vec![prim("put", &[0], None, "element", vec![], Json::Str("file:///granted/a.xml".into()))]), &mut roots, &sha256, Some(&|u: &str| u.starts_with("file:///granted/")))
        .expect("granted");
    assert_eq!(puts.len(), 1);
    assert_eq!(puts[0].text, "<a x=\"1\"><b>t</b><c/><?p d?><!--k--></a>");
}

#[test]
fn all_or_nothing() {
    let root = parse("<a><b/></a>");
    let edit_then_put = |uri: &str| list(&root, true, vec![prim("insertInto", &[0, 0], None, "element", vec![element(&parse("<n/>")).clone()], Json::Null), prim("put", &[0], None, "element", vec![], Json::Str(uri.into()))]);
    // no storage granted: refused before the first edit, `xquf-put-ungranted'
    let (got, after) = run(&edit_then_put("file:///x.xml"), &root);
    assert!(matches!(&got, Err(PulError::Ungranted(m)) if m.starts_with(PUT_UNGRANTED)), "{got:?}");
    assert_eq!(canonical_text(&after), canonical_text(&root));
    // a grant that does not admit the URI: FODC0016 after the edits applied
    // in the arena, and the root as it was
    let mut roots = vec![root.clone()];
    let deny = |_: &str| false;
    let got = apply_granted(&edit_then_put("file:///x.xml"), &mut roots, &sha256, Some(&deny));
    assert!(matches!(got, Err(PulError::Code("FODC0016", _))), "{got:?}");
    assert_eq!(canonical_text(&roots[0]), canonical_text(&root));
    // a serialization error after the edits: the same
    let mut p = edit_then_put("file:///x.xml");
    p.primitives[1].params = Some(Json::Str("<output:serialization-parameters xmlns:output='http://www.w3.org/2010/xslt-xquery-serialization'><output:indent value='maybe'/></output:serialization-parameters>".into()));
    let allow = |_: &str| true;
    let got = apply_granted(&p, &mut roots, &sha256, Some(&allow));
    assert!(matches!(got, Err(PulError::Code("SEPM0017", _))), "{got:?}");
    assert_eq!(canonical_text(&roots[0]), canonical_text(&root));
    // granted: the edit and the put, its text the edited tree
    let puts = apply_granted(&edit_then_put("file:///x.xml"), &mut roots, &sha256, Some(&allow)).unwrap();
    assert_eq!(puts[0].text, "<a><b><n/></b></a>");
    assert_ne!(canonical_text(&roots[0]), canonical_text(&root));
}

#[test]
fn the_checks_are_the_receivers_own() {
    let root = parse("<a x='1'><b/></a>");
    // XUDY0021: two attributes of one name once applied
    let (got, after) = run(&list(&root, true, vec![prim("insertAttributes", &[0], None, "element", vec![attribute("x", "2")], Json::Null)]), &root);
    assert!(matches!(got, Err(PulError::Code("XUDY0021", _))), "{got:?}");
    assert_eq!(canonical_text(&after), canonical_text(&root));
    // ... but not when the list deletes the other (XQUF 3.0 §8.2.3: the end state)
    let (got, _) = run(
        &list(&root, true, vec![prim("insertAttributes", &[0], None, "element", vec![attribute("x", "2")], Json::Null), prim("delete", &[0], Some(name("", "x", "")), "attribute", vec![], Json::Null)]),
        &root,
    );
    assert_eq!(got, Ok(()));
    // XUDY0024: one prefix of one element bound to two URIs
    let (got, _) = run(
        &list(
            &root,
            true,
            vec![
                prim("insertAttributes", &[0], None, "element", vec![prefixed_attribute("p", "urn:1", "y", "1")], Json::Null),
                prim("insertAttributes", &[0], None, "element", vec![prefixed_attribute("p", "urn:2", "z", "1")], Json::Null),
            ],
        ),
        &root,
    );
    assert!(matches!(got, Err(PulError::Code("XUDY0024", _))), "{got:?}");
    // XUDY0031: two puts to one URI
    let mut roots = vec![root.clone()];
    let put = |path: &[usize]| prim("put", path, None, "element", vec![], Json::Str("file:///same.xml".into()));
    let got = apply_granted(&list(&root, true, vec![put(&[0]), put(&[0, 0])]), &mut roots, &sha256, Some(&|_: &str| true));
    assert!(matches!(got, Err(PulError::Code("XUDY0031", _))), "{got:?}");
    // XUDY0015 / 0016 / 0017
    for (kind, value, code) in [("rename", name_json(&name("", "c", "")), "XUDY0015"), ("replaceNode", Json::Null, "XUDY0016"), ("replaceValue", Json::Str("v".into()), "XUDY0017")] {
        let p = || prim(kind, &[0, 0], None, "element", if kind == "replaceNode" { vec![element(&parse("<r/>")).clone()] } else { vec![] }, value.clone());
        let (got, _) = run(&list(&root, true, vec![p(), p()]), &root);
        assert!(matches!(got, Err(PulError::Code(c, _)) if c == code), "{kind}: {got:?}");
    }
}

#[test]
fn types_across_an_update() {
    // a typed tree: the element T, the attribute an ID (carried, as a copy
    // of a validated tree would be)
    let typed = |x: XNode| -> XNode {
        match x {
            XNode::Element { name, namespaces, attributes, children, .. } => XNode::Element {
                name,
                ty: "Q{urn:t}T".into(),
                typed: Some(Default::default()),
                namespaces,
                attributes: attributes
                    .into_iter()
                    .map(|a| match a {
                        XNode::Attribute { name, typed, value, .. } => XNode::Attribute { name, ty: "Q{http://www.w3.org/2001/XMLSchema}ID".into(), typed: typed.map(|t| xpath_ir::pul::Typed { is_id: true, ..t }), value },
                        a => a,
                    })
                    .collect(),
                children,
            },
            x => x,
        }
    };
    let root = typed(element(&parse("<a i='k'><b/></a>")).clone());
    // upd:delete removes its element parent's type (XQUF 3.0 §8.1.7)
    let (got, after) = run(&list(&root, false, vec![prim("delete", &[0], None, "element", vec![], Json::Null)]), &root);
    assert_eq!(got, Ok(()));
    assert!(canonical_text(&after).starts_with(r#"{"kind":"element","name":{"prefix":"","local":"a","uri":""},"type":"Q{http://www.w3.org/2001/XMLSchema}anyType""#), "{}", canonical_text(&after));
    // upd:replaceValue of an attribute: xs:untypedAtomic, no longer an ID (§8.1.9, §8.2.5)
    let (_, after) = run(&list(&root, false, vec![prim("replaceValue", &[], Some(name("", "i", "")), "attribute", vec![], Json::Str("v".into()))]), &root);
    assert!(canonical_text(&after).contains(r#""type":"Q{http://www.w3.org/2001/XMLSchema}untypedAtomic","is-id":false"#), "{}", canonical_text(&after));
    // upd:setToUntyped of what an untyped parent takes in (§8.1.3, §8.2.6)
    let untyped = parse("<u/>");
    let (_, after) = run(&list(&untyped, true, vec![prim("insertInto", &[0], None, "element", vec![root.clone()], Json::Null)]), &untyped);
    assert!(!canonical_text(&after).contains("urn:t") && !canonical_text(&after).contains("XMLSchema}ID"), "{}", canonical_text(&after));
}

#[test]
fn a_renames_namespaces() {
    // a parse declares its bindings: renamed, the element keeps its
    // declaration; the new name's binding reaches its descendants
    let src = parse("<p:a xmlns:p='urn:p'><b/></p:a>");
    let (_, after) = run(&list(&src, true, vec![prim("rename", &[0], None, "element", vec![], name_json(&name("q", "a", "urn:q")))]), &src);
    let mut seen = Vec::new();
    namespaces_of(&after, &mut seen);
    assert_eq!(seen, [r#"q:a [("p", "urn:p"), ("q", "urn:q")]"#, r#":b [("p", "urn:p"), ("q", "urn:q")]"#]);
    // a carried copy keeps its bindings as a parse does: renamed, the old
    // name's stays (XQUF 3.0 §8.1.11, XQUF 3.0 §5.6; cl plan-0456, decision
    // 733 — until then it went, as cl's engine dropped it, cl plan-0444 F2)
    let copy = element(&src).clone();
    let (_, after) = run(&list(&copy, false, vec![prim("rename", &[], None, "element", vec![], name_json(&name("q", "a", "urn:q")))]), &copy);
    let mut seen = Vec::new();
    namespaces_of(&after, &mut seen);
    assert_eq!(seen, [r#"q:a [("p", "urn:p"), ("q", "urn:q")]"#, r#":b [("p", "urn:p"), ("q", "urn:q")]"#]);
    // a renamed attribute's prefix is declared on its element (XQUF 3.0 §8.1.11)
    let src = parse("<a x='1'><b/></a>");
    let (_, after) = run(&list(&src, true, vec![prim("rename", &[0], Some(name("", "x", "")), "attribute", vec![], name_json(&name("r", "x", "urn:r")))]), &src);
    let mut seen = Vec::new();
    namespaces_of(&after, &mut seen);
    assert_eq!(seen, [r#":a [("r", "urn:r")]"#, r#":b [("r", "urn:r")]"#]);
    // a name in no namespace inserted under a default one undeclares it
    let src = parse("<a xmlns='u'/>");
    let (_, after) = run(&list(&src, true, vec![prim("insertInto", &[0], None, "element", vec![element(&parse("<b><c/></b>")).clone()], Json::Null)]), &src);
    let mut seen = Vec::new();
    namespaces_of(&after, &mut seen);
    assert_eq!(seen, [r#":a [("", "u")]"#, r#":b [("", "")]"#, r#":c [("", "")]"#]);
}

#[test]
fn text_and_the_put_text() {
    // replaceValue of a text node to "" leaves no text node (cl DOM:PD-SET-CONTENT)
    let root = parse("<a>t</a>");
    let (_, after) = run(&list(&root, true, vec![prim("replaceValue", &[0, 0], None, "text", vec![], Json::Str(String::new()))]), &root);
    assert!(canonical_text(&after).contains(r#""children":[]"#), "{}", canonical_text(&after));
    // a put's serialization parameters: method text, the XML declaration, one unknown refused by name
    let params = |inner: &str| Some(Json::Str(format!("<output:serialization-parameters xmlns:output='http://www.w3.org/2010/xslt-xquery-serialization'>{inner}</output:serialization-parameters>")));
    for (inner, want) in [
        ("<output:method value='text'/>", Ok("t".to_string())),
        ("<output:omit-xml-declaration value='no'/>", Ok("<?xml version=\"1.0\" encoding=\"UTF-8\"?><a>t</a>".to_string())),
        ("<output:standalone value='yes'/>", Err("xquf-put-params: standalone yes".to_string())),
    ] {
        let mut p = prim("put", &[0], None, "element", vec![], Json::Str("file:///o".into()));
        p.params = params(inner);
        let mut roots = vec![root.clone()];
        let got = apply_granted(&list(&root, true, vec![p]), &mut roots, &sha256, Some(&|_: &str| true)).map(|ps| ps[0].text.clone()).map_err(|e| match e {
            PulError::NotYet(k) => k,
            e => format!("{e:?}"),
        });
        assert_eq!(got, want, "{inner}");
    }
}

/// The is-id of the first attribute named xml:id under X, if any.
fn xml_id_is_id(x: &XNode) -> Option<bool> {
    match x {
        XNode::Document { children } => children.iter().find_map(xml_id_is_id),
        XNode::Element { attributes, children, .. } => attributes
            .iter()
            .find_map(|a| match a {
                XNode::Attribute { name, typed, .. } if name.local == "id" && name.uri == XML => Some(typed.map(|t| t.is_id).unwrap_or(false)),
                _ => None,
            })
            .or_else(|| children.iter().find_map(xml_id_is_id)),
        _ => None,
    }
}

const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// THE DEVICE CONTRACT (cl plan-0457, decision 731): what a host that
/// receives a list may rely on. Storage is the host's to grant (cl
/// plan-0433 F3): with none, a list holding a put is refused before its
/// first edit (C7). An attribute named xml:id is an ID by its name,
/// whatever reached it — a parse with no DTD, an insertion's setToUntyped,
/// a rename to it, its value replaced (C4, C5, C1, C2: the CL engine's one
/// judgment since cl plan-0456, XDM 3.1 `The is-id property is always true
/// for attributes named xml:id'). A rename keeps the bindings the element
/// held, a carried copy as a parse (C6: XQUF 3.0 §8.1.11; cl plan-0456,
/// decision 733). Each cell is judged alone, so a red names its cells.
#[test]
fn the_device_contract() {
    let mut red: Vec<String> = Vec::new();
    let mut cell = |label: &str, ok: bool, saw: String| {
        if !ok {
            red.push(format!("{label}: {saw}"));
        }
    };
    let xml_id = name("xml", "id", XML);
    // C1: an attribute renamed to xml:id (XQUF 3.0 §8.1.11: `If $newName is
    // xml:id, the is-id property of $target is set to true')
    let src = parse("<a x='i'/>");
    let (got, after) = run(&list(&src, true, vec![prim("rename", &[0], Some(name("", "x", "")), "attribute", vec![], name_json(&xml_id))]), &src);
    cell("C1 renamed to xml:id", got.is_ok() && xml_id_is_id(&after) == Some(true), format!("{got:?} {}", canonical_text(&after)));
    // C2: an xml:id's value replaced (upd:replaceValue's removeType, XQUF 3.0
    // §8.2.5, beside XDM 3.1's `always'; cl plan-0456 F3)
    let src = parse("<a xml:id='i'/>");
    let (got, after) = run(&list(&src, true, vec![prim("replaceValue", &[0], Some(xml_id.clone()), "attribute", vec![], Json::Str("j".into()))]), &src);
    cell("C2 xml:id's value replaced", got.is_ok() && xml_id_is_id(&after) == Some(true), format!("{got:?} {}", canonical_text(&after)));
    // C4: the device's parse, no DTD
    cell("C4 parsed", xml_id_is_id(&src) == Some(true), canonical_text(&src));
    // C5: inserted under an untyped target (setToUntyped, XQUF 3.0 §8.2.6)
    let untyped = parse("<u/>");
    let (got, after) = run(&list(&untyped, true, vec![prim("insertInto", &[0], None, "element", vec![element(&src).clone()], Json::Null)]), &untyped);
    cell("C5 inserted", got.is_ok() && xml_id_is_id(&after) == Some(true), format!("{got:?} {}", canonical_text(&after)));
    // C5c, the control: an ID by its type, not its name, is no ID once
    // setToUntyped has applied (XQUF 3.0 §8.2.6: `is-id is set to false if
    // the attribute name is not xml:id')
    let by_type = match element(&parse("<a i='k'/>")).clone() {
        XNode::Element { name, ty, typed, namespaces, attributes, children } => XNode::Element {
            name,
            ty,
            typed,
            namespaces,
            attributes: attributes.into_iter().map(|a| match a {
                XNode::Attribute { name, typed, value, .. } => XNode::Attribute { name, ty: "Q{http://www.w3.org/2001/XMLSchema}ID".into(), typed: typed.map(|t| xpath_ir::pul::Typed { is_id: true, ..t }), value },
                a => a,
            }).collect(),
            children,
        },
        x => x,
    };
    let (got, after) = run(&list(&untyped, true, vec![prim("insertInto", &[0], None, "element", vec![by_type], Json::Null)]), &untyped);
    cell("C5c control: an ID by type, untyped", got.is_ok() && canonical_text(&after).contains(r#""value":"k""#) && !canonical_text(&after).contains(r#""is-id":true"#), format!("{got:?} {}", canonical_text(&after)));
    // C6: a carried copy renamed keeps its old name's binding
    let copy = element(&parse("<p:a xmlns:p='urn:p'><b/></p:a>")).clone();
    let (got, after) = run(&list(&copy, false, vec![prim("rename", &[], None, "element", vec![], name_json(&name("q", "a", "urn:q")))]), &copy);
    let mut seen = Vec::new();
    namespaces_of(&after, &mut seen);
    cell("C6 a renamed copy's bindings", got.is_ok() && seen.iter().all(|s| s.contains(r#"("p", "urn:p")"#)), format!("{got:?} {seen:?}"));
    // C7: storage ungranted unless the host grants it
    let root = parse("<a><b/></a>");
    let edit_then_put = list(&root, true, vec![prim("insertInto", &[0, 0], None, "element", vec![element(&parse("<n/>")).clone()], Json::Null), prim("put", &[0], None, "element", vec![], Json::Str("file:///granted/a.xml".into()))]);
    let (got, after) = run(&edit_then_put, &root);
    cell("C7 apply: ungranted", matches!(&got, Err(PulError::Ungranted(m)) if m.starts_with(PUT_UNGRANTED)) && canonical_text(&after) == canonical_text(&root), format!("{got:?}"));
    let mut roots = vec![root.clone()];
    let got = apply_granted(&edit_then_put, &mut roots, &sha256, None);
    cell("C7 no grant: ungranted", matches!(&got, Err(PulError::Ungranted(_))) && canonical_text(&roots[0]) == canonical_text(&root), format!("{got:?}"));
    let got = apply_granted(&edit_then_put, &mut roots, &sha256, Some(&|u: &str| u.starts_with("file:///other/")));
    cell("C7 not admitted: FODC0016", matches!(&got, Err(PulError::Code("FODC0016", _))) && canonical_text(&roots[0]) == canonical_text(&root), format!("{got:?}"));
    let got = apply_granted(&edit_then_put, &mut roots, &sha256, Some(&|u: &str| u.starts_with("file:///granted/")));
    cell("C7 granted: staged", matches!(&got, Ok(p) if p.len() == 1 && p[0].text == "<a><b><n/></b></a>"), format!("{got:?}"));
    drop(cell);
    assert!(red.is_empty(), "the device contract, red:\n{}", red.join("\n"));
}
