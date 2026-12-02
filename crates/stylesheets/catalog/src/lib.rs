// catalog — compiled from catalog.xsl by tools/compile-stylesheet-rust.lisp
//
// GENERATED — DO NOT EDIT.
//
//   engine revision : d50b4a31
//   Regenerate, from the CL project root: sbcl --non-interactive --load ~/quicklisp/setup.lisp --eval '(load "tools/compile-stylesheet-rust.lisp")' --eval '(cl-xml-vocabularies/rust-stylesheet:compile-stylesheet-to-rust (merge-pathnames "corpus/catalog.xsl" (cl-xml-vocabularies/rust-stylesheet:rust-tree)) :name "catalog")'

//! The stylesheet `catalog.xsl`, compiled to Rust over the `xdm` kernel.
//!
//! The signature of [`transform`] is the memory contract: the source
//! document is borrowed for `'d`, every focus and binding carries `'d`,
//! and the result is a separate owned tree written through the builder.
#![allow(clippy::all, unused_variables, unused_mut, unused_parens)]

use xdm::builder::Builder;
use xdm::error::{XdmError, XdmResult};
use xdm::rt;
use xdm::rt::Item;
use xdm::serialize::{Method, SerializationParams};
use xdm::tree::{Document, NodeKind, NodeRef, QName};

/// The stylesheet's xsl:output, as far as the kernel's serializer goes.
pub const OUTPUT: SerializationParams = SerializationParams { omit_xml_declaration: true, ..SerializationParams::DEFAULT };

/// The global variables and parameters, evaluated once, eagerly.
pub struct Globals<'d> {
    pub arena: &'d xdm::arena::TreeArena,
    pub source: Option<&'d Document>,
    pub result_hrefs: std::cell::RefCell<Vec<String>>,
    pub documents: rt::DocumentPool<'d>,
    pub accs: rt::AccCache<'d>,
    pub acc_restrict: std::cell::RefCell<Vec<(usize, rt::AccApplicable)>>,
    pub ser: std::cell::RefCell<SerializationParams>,
    _d: std::marker::PhantomData<&'d ()>,
}

fn globals<'d>(focus: &rt::Focus<'d>, arena: &'d xdm::arena::TreeArena) -> XdmResult<Globals<'d>> {
    let source: Option<&'d Document> = focus.item.as_ref().and_then(|i| i.as_node()).map(|n| n.document());
    let tunnel: &rt::Params<'d> = &[];
    let _ = tunnel;
    let documents: rt::DocumentPool<'d> = Default::default();
    let acc_restrict: std::cell::RefCell<Vec<(usize, rt::AccApplicable)>> = Default::default();
    Ok(Globals { arena, source, result_hrefs: Default::default(), documents, accs: Default::default(), acc_restrict, ser: std::cell::RefCell::new(OUTPUT), _d: std::marker::PhantomData })
}

/// Apply the stylesheet to DOC, writing the result into OUT.
pub fn transform<'s>(doc: &'s Document, out: &mut Builder, ser: &mut SerializationParams) -> XdmResult<()> {
    let arena = xdm::arena::TreeArena::new();
    rt::generate_id_reset();
    rt::current_datetime_reset();
    rt::synthesised_ns_reset();
    transform_in(doc, &arena, out, ser)
}

/// The source as xsl:strip-space / xsl:preserve-space leave it.
fn strip_source<'d>(doc: &'d Document, arena: &'d xdm::arena::TreeArena) -> &'d Document {
    let _ = arena;
    doc
}

fn transform_in<'d>(doc: &'d Document, arena: &'d xdm::arena::TreeArena, out: &mut Builder, ser: &mut SerializationParams) -> XdmResult<()> {
    let doc = strip_source(doc, arena);
    let root: rt::Seq<'d> = vec![Item::Node(doc.root_ref())];
    let g = globals(&rt::Focus::of_node(doc.root_ref()), arena)?;
    apply_templates_default(&g, &root, out, &[], &[])?;
    *ser = g.ser.borrow().clone();
    if ser.undeclare_prefixes && !matches!(ser.method, Method::Html | Method::Text) {
        return Err(XdmError::new("SEPM0010", "undeclare-prefixes=\"yes\" with XML version 1.0: prefix undeclaration is not possible in Namespaces in XML 1.0"));
    }
    out.check()
}

/// The stylesheet's modes, carried into named templates so that
/// `xsl:apply-templates mode="#current"` can name the caller's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Default,
}

fn apply_templates_by_mode<'d>(g: &Globals<'d>, mode: Mode, seq: &[Item<'d>], out: &mut Builder, params: &rt::Params<'d>, tunnel: &rt::Params<'d>) -> XdmResult<()> {
    match mode {
        Mode::Default => apply_templates_default(g, seq, out, params, tunnel),
    }
}

/// xsl:apply-templates in the default mode: the templates
/// in conflict-resolution order, then the built-in rules.
fn apply_templates_default<'d>(g: &Globals<'d>, seq: &[Item<'d>], out: &mut Builder, params: &rt::Params<'d>, tunnel: &rt::Params<'d>) -> XdmResult<()> {
    let size = seq.len();
    for (i, item) in seq.iter().enumerate() {
        let focus = rt::Focus { item: Some(item.clone()), position: i + 1, size };
        match_from_default(g, &focus, out, params, tunnel, 0)?;
    }
    Ok(())
}

/// The rules of the default mode from position `start`, then the built-in rule.
fn match_from_default<'d>(g: &Globals<'d>, focus: &rt::Focus<'d>, out: &mut Builder, params: &rt::Params<'d>, tunnel: &rt::Params<'d>, start: usize) -> XdmResult<()> {
    let _ = start;
    if let Some(item) = &focus.item {
        if start <= 0 && t1_matches(g, item)? {
            return t1(g, focus, out, params, tunnel);
        }
        if start <= 1 && t2_matches(g, item)? {
            return t2(g, focus, out, params, tunnel);
        }
        if start <= 2 && t0_matches(g, item)? {
            return t0(g, focus, out, params, tunnel);
        }
    }
    rt::builtin_rule(focus, out, rt::OnNoMatch::Default, |s, o| apply_templates_default(g, s, o, params, tunnel))
}

// template 0: match=/ priority=-0.5
fn t0_matches<'d>(g: &Globals<'d>, item: &Item<'d>) -> XdmResult<bool> {
    let node: NodeRef<'d> = match item { Item::Node(n) => *n, _ => return Ok(false) };
    Ok(node.kind() == NodeKind::Document)
}

fn t0<'d>(g: &Globals<'d>, focus: &rt::Focus<'d>, out: &mut Builder, params: &rt::Params<'d>, tunnel: &rt::Params<'d>) -> XdmResult<()> {
    let focus = focus.clone();
    let _ = params;
    out.start_element(QName::new(None, None, "report"));
        out.attribute(QName::new(None, None, "owner"), &{ let mut s = String::new(); s.push_str(&rt::avt_string(&rt::attribute_step(&rt::child_step(&focus.context()?, rt::NameTest::Local("catalog"))?, rt::NameTest::Local("owner"))?)?); s });
        out.attribute(QName::new(None, None, "items"), &{ let mut s = String::new(); s.push_str(&rt::avt_string(&rt::fn_count(&rt::child_step(&rt::child_step(&focus.context()?, rt::NameTest::Local("catalog"))?, rt::NameTest::Any)?))?); s });
        {
            { let at_params: &rt::Params<'d> = &[]; apply_templates_default(g, &rt::child_step(&rt::child_step(&focus.context()?, rt::NameTest::Local("catalog"))?, rt::NameTest::Local("book"))?, out, at_params, tunnel)?; }
            out.start_element(QName::new(None, None, "others"));
                {
                    let seq: rt::Seq<'d> = rt::per_node(rt::child_step(&focus.context()?, rt::NameTest::Local("catalog"))?, |one: rt::Seq<'d>| -> XdmResult<rt::Seq<'d>> { Ok(rt::filter(rt::child_step(&one, rt::NameTest::Any)?, |focus: &rt::Focus<'d>| -> XdmResult<rt::Seq<'d>> { Ok(rt::fn_not(&rt::self_step(&focus.context()?, rt::NameTest::Local("book"))?)?) })?) })?;
                    let size = seq.len();
                    for (i, item) in seq.iter().enumerate() {
                        let focus = rt::Focus { item: Some(item.clone()), position: i + 1, size };
                        let _ = &focus;
                        out.start_element(QName::new(None, None, "other"));
                            out.attribute(QName::new(None, None, "kind"), &{ let mut s = String::new(); s.push_str(&rt::avt_string(&rt::fn_name(&focus.context()?)?)?); s });
                            out.attribute(QName::new(None, None, "title"), &{ let mut s = String::new(); s.push_str(&rt::avt_string(&rt::child_step(&focus.context()?, rt::NameTest::Local("title"))?)?); s });
                        out.end_element();
                    }
                }
            out.end_element();
            let v_total: rt::Seq<'d> = rt::fn_sum(&rt::attribute_step(&rt::child_step(&rt::child_step(&focus.context()?, rt::NameTest::Local("catalog"))?, rt::NameTest::Local("book"))?, rt::NameTest::Local("price"))?)?;
            let _ = &v_total;
            out.start_element(QName::new(None, None, "total"));
                rt::value_of(out, &v_total.clone(), &String::from(" "))?;
            out.end_element();
        }
    out.end_element();
    Ok(())
}

// template 1: match=book[@price = 0] priority=2
fn t1_matches<'d>(g: &Globals<'d>, item: &Item<'d>) -> XdmResult<bool> {
    let node: NodeRef<'d> = match item { Item::Node(n) => *n, _ => return Ok(false) };
    let s0 = |node: NodeRef<'d>| -> XdmResult<bool> {
        if !rt::matches_step(node, rt::StepAxis::Child, rt::StepTest::Name(rt::NameTest::Local("book"))) {
            return Ok(false);
        }
        let preds: [&dyn Fn(&rt::Focus<'d>) -> XdmResult<rt::Seq<'d>>; 1] = [
            &|focus: &rt::Focus<'d>| -> XdmResult<rt::Seq<'d>> { Ok(rt::boolean(rt::general_compare(&rt::attribute_step(&focus.context()?, rt::NameTest::Local("price"))?, &rt::integer(0), rt::Cmp::Eq, &NS_0)?)) },
        ];
        return rt::pattern_predicates_match(node, rt::StepAxis::Child, rt::StepTest::Name(rt::NameTest::Local("book")), &preds);
        Ok(true)
    };
    rt::matches_path(node, &[rt::PatternStep::Step(&s0)], false)
}

fn t1<'d>(g: &Globals<'d>, focus: &rt::Focus<'d>, out: &mut Builder, params: &rt::Params<'d>, tunnel: &rt::Params<'d>) -> XdmResult<()> {
    let focus = focus.clone();
    let _ = params;
    out.start_element(QName::new(None, None, "free"));
        out.attribute(QName::new(None, None, "id"), &{ let mut s = String::new(); s.push_str(&rt::avt_string(&rt::attribute_step(&focus.context()?, rt::NameTest::Local("id"))?)?); s });
        rt::value_of(out, &rt::child_step(&focus.context()?, rt::NameTest::Local("title"))?, &String::from(" "))?;
    out.end_element();
    Ok(())
}

// template 2: match=book priority=0.0
fn t2_matches<'d>(g: &Globals<'d>, item: &Item<'d>) -> XdmResult<bool> {
    let node: NodeRef<'d> = match item { Item::Node(n) => *n, _ => return Ok(false) };
    let s0 = |node: NodeRef<'d>| -> XdmResult<bool> {
        if !rt::matches_step(node, rt::StepAxis::Child, rt::StepTest::Name(rt::NameTest::Local("book"))) {
            return Ok(false);
        }
        Ok(true)
    };
    rt::matches_path(node, &[rt::PatternStep::Step(&s0)], false)
}

fn t2<'d>(g: &Globals<'d>, focus: &rt::Focus<'d>, out: &mut Builder, params: &rt::Params<'d>, tunnel: &rt::Params<'d>) -> XdmResult<()> {
    let focus = focus.clone();
    let _ = params;
    {
        let v_n: rt::Seq<'d> = rt::fn_count(&rt::child_step(&focus.context()?, rt::NameTest::Local("author"))?);
        let _ = &v_n;
        out.start_element(QName::new(None, None, "entry"));
            out.attribute(QName::new(None, None, "pos"), &{ let mut s = String::new(); s.push_str(&rt::avt_string(&rt::fn_position(&focus)?)?); s });
            out.attribute(QName::new(None, None, "of"), &{ let mut s = String::new(); s.push_str(&rt::avt_string(&rt::fn_last(&focus)?)?); s });
            out.attribute(QName::new(None, None, "id"), &{ let mut s = String::new(); s.push_str(&rt::avt_string(&rt::attribute_step(&focus.context()?, rt::NameTest::Local("id"))?)?); s });
            {
                let name = String::from("authors");
                let qname = rt::attribute_name(&name, NS_0.bindings)?;
                let value = rt::simple_content(&v_n.clone(), &String::from(" "))?;
                out.attribute(qname, &value);
            }
            rt::value_of(out, &rt::child_step(&focus.context()?, rt::NameTest::Local("title"))?, &String::from(" "))?;
            if rt::general_compare(&rt::attribute_step(&focus.context()?, rt::NameTest::Local("format"))?, &rt::string("paperback"), rt::Cmp::Eq, &NS_0)? {
                out.text(" [pb]");
            } else if rt::general_compare(&v_n.clone(), &rt::integer(1), rt::Cmp::Gt, &NS_0)? {
                out.text(" [");
                rt::value_of(out, &rt::child_step(&focus.context()?, rt::NameTest::Local("author"))?, &String::from(", "))?;
                out.text("]");
            } else {
                out.text(" [");
                rt::value_of(out, &rt::fn_concat(&[rt::child_step(&focus.context()?, rt::NameTest::Local("author"))?, rt::string(", "), rt::attribute_step(&focus.context()?, rt::NameTest::Local("year"))?])?, &String::from(" "))?;
                out.text("]");
            }
            if rt::general_compare(&rt::attribute_step(&focus.context()?, rt::NameTest::Local("year"))?, &rt::integer(2020), rt::Cmp::Gt, &NS_0)? {
                out.start_element(QName::new(None, None, "recent"));
                out.end_element();
            }
        out.end_element();
    }
    Ok(())
}

/// Invoke the stylesheet by calling the named template NAME (`Q{uri}local`)
/// with DOC's root as the focus — or, with no source, an ABSENT focus
/// (XSLT 3.0 §2.3.4), which a body reading `.` meets as XPDY0002.
pub fn call_template<'d>(name: &str, doc: Option<&'d Document>, out: &mut Builder, ser: &mut SerializationParams) -> XdmResult<()> {
    let arena = xdm::arena::TreeArena::new();
    let doc = doc.map(|d| strip_source(d, &arena));
    let focus = match doc { Some(d) => rt::Focus::of_node(d.root_ref()), None => rt::Focus::absent() };
    let g = globals(&focus, &arena)?;
    let called = match name {
        _ => Err(XdmError::new("XTDE0040", "no named template matches the initial template name")),
    };
    called?;
    *ser = g.ser.borrow().clone();
    if ser.undeclare_prefixes && !matches!(ser.method, Method::Html | Method::Text) {
        return Err(XdmError::new("SEPM0010", "undeclare-prefixes=\"yes\" with XML version 1.0: prefix undeclaration is not possible in Namespaces in XML 1.0"));
    }
    out.check()
}

// The static namespace context of each expression that may cast to xs:QName.
static NS_0: rt::StaticNs = rt::StaticNs { bindings: &[("xsl", "http://www.w3.org/1999/XSL/Transform")], default_element: None };

