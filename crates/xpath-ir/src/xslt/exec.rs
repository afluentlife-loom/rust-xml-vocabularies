//! The evaluator: a compiled stylesheet's instructions written into the
//! kernel's Builder (destination passing, as the AOT crate's generated code
//! writes them), its expressions the plan's, its run-time the kernel's
//! (xdm::rt) wherever the AOT crate has one.

use super::ir::*;
use super::pattern::Pattern;
use super::{RuleCtx, ITERATE_BREAK, ITERATE_NEXT};
use crate::ctx::{coerce, Cx, Dyn, Frame};
use crate::plan::{Expr, Ext};
use crate::types::SeqType;
use std::rc::Rc;
use std::sync::Arc;
use xdm::builder::Builder;
use xdm::rt::{self, Focus, Item, OnNoMatch, Seq};
use xdm::tree::QName;
use xdm::{AtomicValue, NodeKind, NodeRef, Visit, XdmError, XdmResult};

pub type R = XdmResult<()>;

fn arena<'d>(d: &Dyn<'d>) -> XdmResult<&'d xdm::arena::TreeArena> {
    d.arena.ok_or_else(|| XdmError::new("XDMK0001", "no arena to construct a node in"))
}

pub(super) fn sheet(d: &Dyn<'_>) -> XdmResult<Arc<Stylesheet>> {
    d.xsl.sheet.borrow().clone().ok_or_else(|| XdmError::new("XDMK0001", "no stylesheet is running"))
}

/// E evaluated by an instruction: current() is the instruction's context
/// item while it runs (XSLT 3.0 §20.4.1).
pub fn ev<'d>(e: &Expr, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let d = cx.dynx();
    let prev = d.xsl.current.replace(cx.focus.item.clone());
    let r = e.eval(cx);
    *d.xsl.current.borrow_mut() = prev;
    r
}

pub(super) fn ebv<'d>(e: &Expr, cx: &Cx<'_, 'd>) -> XdmResult<bool> {
    let v = ev(e, cx)?;
    crate::funcs::ebv(&v)
}

/// ITEMS placed by xsl:sequence's rules (§5.7.1-2): at a sequence's top
/// level each item as itself; in content a node copied, adjacent atomic
/// values one text node, an array's members flattened, a map XTDE0450.
pub fn push_items<'d>(out: &mut Builder, items: &[Item<'d>]) {
    for item in items {
        match item {
            Item::Atomic(a) => {
                out.atomic(a);
            }
            Item::Function(f) => {
                out.function_item(f);
            }
            Item::Map(_) => {
                out.value_item(item);
            }
            Item::Array(a) => {
                if out.at_sequence_top() {
                    out.value_item(item);
                } else {
                    for m in a.iter() {
                        push_items(out, m);
                    }
                }
            }
            Item::Node(n) => {
                if out.at_sequence_top() {
                    out.existing_node(*n);
                } else {
                    rt::copy_of(out, std::slice::from_ref(item));
                    let _ = n;
                }
            }
        }
    }
}

/// xsl:copy-of's copies (§11.9.1): every node a new one, at a sequence's
/// top level too.
pub fn copy_items<'d>(out: &mut Builder, items: &[Item<'d>], copy_namespaces: bool) {
    for item in items {
        match item {
            Item::Node(n) if !copy_namespaces && n.kind() == NodeKind::Element => copy_no_namespaces(out, *n),
            Item::Node(n) if !copy_namespaces && n.kind() == NodeKind::Document => {
                let opened = out.start_document_of(*n);
                if !opened {
                    out.begin_item();
                }
                n.children().for_each(|c| if c.kind() == NodeKind::Element { copy_no_namespaces(out, c) } else { rt::copy_node(out, c) });
                if opened {
                    out.end_document();
                } else {
                    out.end_item();
                }
            }
            Item::Node(_) | Item::Atomic(_) | Item::Function(_) => rt::copy_of(out, std::slice::from_ref(item)),
            Item::Map(_) => {
                out.value_item(item);
            }
            Item::Array(a) => {
                if out.at_sequence_top() {
                    out.value_item(item);
                } else {
                    for m in a.iter() {
                        copy_items(out, m, copy_namespaces);
                    }
                }
            }
        }
    }
}

/// The snapshot of N (XSLT 3.0 §18.4, fn:snapshot): a deep copy, under a copy
/// of each of N's ancestors that has its name, its attributes, its namespaces
/// and its base URI, and no child but the one that leads to N's copy. The
/// answer is N's copy; an attribute's or a namespace node's is that of the
/// parent's copy.
pub fn snapshot<'d>(n: NodeRef<'_>, arena: &'d xdm::arena::TreeArena) -> XdmResult<NodeRef<'d>> {
    let mut above = Vec::new();
    let mut top = n;
    while let Some(p) = top.parent() {
        above.push(p);
        top = p;
    }
    above.reverse();
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    let documented = above.first().is_some_and(|a| a.kind() == NodeKind::Document);
    let elements = &above[usize::from(documented)..];
    let base = n.document().base_uri.as_deref();
    if documented {
        b.start_document_of(n);
    }
    if let Some(u) = base {
        b.set_base_uri(u);
    }
    for a in elements {
        rt::copy_shallow(&mut b, *a, true);
        for at in a.attributes() {
            rt::copy_node(&mut b, at);
        }
    }
    let inside = matches!(n.kind(), NodeKind::Attribute | NodeKind::Namespace) && !above.is_empty();
    if !inside {
        rt::copy_content_node(&mut b, n);
    }
    for _ in elements {
        b.end_element();
    }
    if documented {
        b.end_document();
    }
    let lost = || XdmError::new("XDMK0001", "fn:snapshot: the copy has no node for the one copied"); // kernel-internal: not a spec code
    let mut at = b.finish_items(arena, None)?.first().and_then(Item::as_node).ok_or_else(lost)?;
    for _ in usize::from(inside)..above.len() {
        at = at.children().next().ok_or_else(lost)?;
    }
    if inside {
        let same = |c: &NodeRef<'_>| match (c.name(), n.name()) {
            (Some(x), Some(y)) => x.same_expanded(y),
            (x, y) => x.is_none() && y.is_none(),
        };
        at = match n.kind() {
            NodeKind::Attribute => at.attributes().find(same),
            _ => at.namespaces().into_iter().find(same),
        }
        .ok_or_else(lost)?;
    }
    Ok(at)
}

/// An element copied with copy-namespaces="no": only the bindings its own
/// names use travel.
/// The source's depth on the kernel's worklist, not the stack (cl
/// plan-0637: the recursion died at 27,406 nested elements natively).
fn copy_no_namespaces(out: &mut Builder, n: NodeRef<'_>) {
    let _ = n.walk::<std::convert::Infallible>(|v| {
        Ok(match v {
            Visit::Enter(n) if n.kind() == NodeKind::Element => {
                let name = n.name().expect("named").clone();
                if let (Some(u), p) = (name.namespace.as_deref(), name.prefix.as_deref().unwrap_or("")) {
                    let (u, p) = (u.to_string(), p.to_string());
                    out.start_element(name);
                    out.namespace(&p, &u);
                } else {
                    out.start_element(name);
                }
                for a in n.attributes() {
                    out.attribute(a.name().expect("named").clone(), a.value().unwrap_or(""));
                }
                true
            }
            Visit::Enter(n) => {
                rt::copy_node(out, n);
                false
            }
            Visit::Leave(n) => {
                if n.kind() == NodeKind::Element {
                    out.end_element();
                }
                false
            }
        })
    });
}

/// A sequence constructor's value as a sequence (§5.7.2): a builder in
/// sequence mode, in temporary output state.
pub fn seq_ctor<'d>(body: &[Instr], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    seq_ctor_in(body, true, cx)
}

/// A sequence constructor's value as a sequence, in the output state
/// TEMPORARY says: a template's body evaluated to its `as' type is in its
/// caller's (XSLT 3.0 §25.2), so a text node it writes with
/// disable-output-escaping keeps the mark into a final tree (cl plan-0628).
pub fn seq_ctor_in<'d>(body: &[Instr], temporary: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    b.set_temporary(temporary);
    run(body, cx, &mut b)?;
    b.finish_items(arena(cx.dynx())?, None)
}

/// A temporary tree (§9.4): the constructor's value under a new document
/// node, its base URI the variable's.
pub fn temp_tree<'d>(body: &[Instr], base: Option<&str>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let mut b = Builder::new();
    b.set_temporary(true);
    b.begin_document_content();
    run(body, cx, &mut b)?;
    b.end_document_content();
    b.check()?;
    if let Some(base) = base {
        b.set_base_uri(base);
    }
    let doc = arena(cx.dynx())?.alloc(b.finish());
    Ok(vec![Item::Node(doc.root_ref())])
}

/// A variable's or parameter's value (§9.3), converted to its declared type
/// by the function conversion rules.
pub fn value<'d>(v: &Value, ty: &Option<SeqType>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    value_as(v, ty, cx, Some("XTTE0570"))
}

/// [`value`] with a failed conversion given CODE ([`as_xslt`]), or left as
/// XPath raises it (None: an accumulator rule's value, XPTY0004 as the CL
/// engine and the W3C cases accumulator-038 and stream-203 have it; cl
/// plan-0666).
#[inline(never)]
pub fn value_as<'d>(v: &Value, ty: &Option<SeqType>, cx: &Cx<'_, 'd>, code: Option<&'static str>) -> XdmResult<Seq<'d>> {
    let seq = match v {
        Value::Select(e) => ev(e, cx)?,
        Value::Content(body, base) => {
            if ty.is_some() {
                seq_ctor(body, cx)?
            } else {
                temp_tree(body, base.as_deref(), cx)?
            }
        }
        Value::Empty => {
            if ty.is_some() {
                Vec::new()
            } else {
                rt::string("")
            }
        }
    };
    match ty {
        Some(t) => match code {
            Some(code) => as_xslt(coerce(seq, t, "a variable's value", cx.dynx()), code),
            None => coerce(seq, t, "a variable's value", cx.dynx()),
        },
        None => Ok(seq),
    }
}

/// E, an xsl:iterate parameter's initial value refused, as XTSE3520 when V
/// is empty (cl plan-0666); out of [`run`]'s frame.
#[cold]
#[inline(never)]
pub(super) fn iterate_mandatory(e: XdmError, v: &Value) -> XdmError {
    if matches!(v, Value::Empty) && e.code == "XTTE0570" {
        XdmError::new("XTSE3520", "an xsl:iterate parameter is implicitly mandatory")
    } else {
        e
    }
}

/// XTTE3090 when template T's xsl:context-item is required and FOCUS has no
/// context item (XSLT 3.0 §10.1.1; cl plan-0666), not the XPDY0002 a read
/// of it would raise later — asked where a template can be invoked without
/// one, xsl:call-template and the initial template (a rule always has the
/// item it matched), and out of [`invoke`]'s frame, which every level of a
/// recursion holds.
#[inline(never)]
pub(crate) fn context_required(t: usize, focus: &Focus<'_>, cx: &Cx<'_, '_>) -> R {
    if focus.item.is_none() && sheet(cx.dynx())?.templates[t].context_required {
        return Err(XdmError::new("XTTE3090", "the template's xsl:context-item is required and the context item is absent"));
    }
    Ok(())
}

/// Template parameter P's value: SUPPLIED converted to its type (XTTE0590),
/// else its default (XTTE0600, the CL engine's code, the W3C case
/// error-0600a's; XTDE0700 when it has no select and no content and its type
/// refuses the empty sequence, implicitly mandatory; XTDE0700 for a required
/// one), cl plan-0666 — out of [`invoke`]'s frame, which every level of a
/// recursion holds while the template's body runs.
#[inline(never)]
fn bind_param<'d>(p: &Param, supplied: Option<Seq<'d>>, inner: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    match supplied {
        Some(v) => match &p.ty {
            Some(t) => as_xslt(coerce(v, t, "a template parameter", inner.dynx()), "XTTE0590"),
            None => Ok(v),
        },
        None if p.required => Err(XdmError::new("XTDE0700", format!("the required parameter ${} is not supplied", p.name))),
        None => value_as(&p.value, &p.ty, inner, Some("XTTE0600")).map_err(|e| implicitly_mandatory(e, p)),
    }
}

/// A template's result V converted to its `as' TY, XTTE0505 when it cannot
/// be (cl plan-0666); out of [`invoke`]'s frame.
#[inline(never)]
fn template_result<'d>(v: Seq<'d>, ty: &SeqType, d: &Dyn<'d>) -> XdmResult<Seq<'d>> {
    as_xslt(coerce(v, ty, "a template's result", d), "XTTE0505")
}

/// E, a template parameter's default refused, as XTDE0700 when P has no
/// select and no content (implicitly mandatory, not supplied; cl
/// plan-0666); out of [`invoke`]'s frame.
#[cold]
#[inline(never)]
fn implicitly_mandatory(e: XdmError, p: &Param) -> XdmError {
    if matches!(p.value, Value::Empty) && e.code == "XTTE0600" {
        XdmError::new("XTDE0700", format!("the parameter ${} is implicitly mandatory and is not supplied", p.name))
    } else {
        e
    }
}

/// R, a value's conversion to a declared type (XSLT 3.0 §9.3's `as'), with
/// the conversion's own failure — XPath's XPTY0004, or FORG0001 from a cast
/// of an untyped value — given the code XSLT names for the place (cl
/// plan-0666, decision 1133): XTTE0570 a variable's value, XTTE0590 a
/// parameter's supplied value, XTTE0505 a template's result, XTTE0780 a
/// function's, XTDE0700 an implicitly mandatory parameter's absent value.
/// Any other error, and one of these raised while the value was evaluated,
/// keeps its code.
pub(crate) fn as_xslt<T>(r: XdmResult<T>, code: &'static str) -> XdmResult<T> {
    match r {
        Ok(v) => Ok(v),
        Err(e) => Err(recoded(e, code)),
    }
}

/// [`as_xslt`]'s error, out of its callers' frames.
#[cold]
#[inline(never)]
fn recoded(e: XdmError, code: &'static str) -> XdmError {
    if matches!(e.code.as_str(), "XPTY0004" | "FORG0001") && e.name.is_none() {
        XdmError::new(code, e.message)
    } else {
        e
    }
}

/// ITEMS with every array flattened (XSLT 3.0 §5.7.2: atomizing an array
/// atomizes its members).
pub(super) fn flat<'d>(items: Seq<'d>) -> Seq<'d> {
    if !items.iter().any(|i| matches!(i, Item::Array(_))) {
        return items;
    }
    let mut out = Vec::new();
    fn go<'d>(i: Item<'d>, out: &mut Seq<'d>) {
        match i {
            Item::Array(a) => a.iter().for_each(|m| m.iter().for_each(|x| go(x.clone(), out))),
            other => out.push(other),
        }
    }
    items.into_iter().for_each(|i| go(i, &mut out));
    out
}

pub(super) fn simple<'d>(items: Seq<'d>, sep: &str) -> XdmResult<String> {
    rt::simple_content(&flat(items), sep)
}

fn avt<'d>(a: &Avt, cx: &Cx<'_, 'd>) -> XdmResult<String> {
    let mut out = String::new();
    for p in &a.0 {
        match p {
            AvtPart::Lit(s) => out.push_str(s),
            AvtPart::Expr(e) => out.push_str(&simple(ev(e, cx)?, " ")?),
            // XSLT 1.0 behaviour (§3.9): the first item only
            AvtPart::First(e) => out.push_str(&simple(ev(e, cx)?.into_iter().take(1).collect(), " ")?),
        }
    }
    Ok(out)
}

pub(super) fn opt_avt<'d>(a: &Option<Avt>, cx: &Cx<'_, 'd>) -> XdmResult<Option<String>> {
    a.as_ref().map(|a| avt(a, cx)).transpose()
}

/// The string a select or a constructor gives (§5.7.2 simple content),
/// SEPARATOR between the items: of a comment, a processing instruction or a
/// namespace always a space, of an attribute or a text node a space for a
/// select and nothing for a constructor where none is written.
fn content_string<'d>(select: &Option<Expr>, body: &[Instr], sep: Option<&str>, cx: &Cx<'_, 'd>) -> XdmResult<String> {
    match select {
        Some(e) => simple(ev(e, cx)?, sep.unwrap_or(" ")),
        None => simple(seq_ctor(body, cx)?, sep.unwrap_or("")),
    }
}

pub fn run<'d>(body: &[Instr], cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    for i in body {
        instr(i, cx, out)?;
    }
    Ok(())
}

/// A lexical QName computed at run time, read in NS (`""' the default
/// namespace, used when DEFAULT says so): (prefix, URI); CODE for a name
/// that is not one, UNBOUND for a prefix NS does not bind.
fn computed_name(name: &str, ns: &[(String, String)], default: bool, code: &str, unbound: &str) -> XdmResult<(Option<String>, Option<String>, String)> {
    let name = name.trim();
    if let Some(rest) = name.strip_prefix("Q{") {
        if let Some((u, l)) = rest.split_once('}') {
            if rt::is_ncname(l) {
                return Ok((None, Some(u.to_string()).filter(|u| !u.is_empty()), l.to_string()));
            }
        }
        return Err(XdmError::new(code, format!("{name} is not a lexical QName")));
    }
    let (p, l) = match name.split_once(':') {
        Some((p, l)) => (Some(p), l),
        None => (None, name),
    };
    if !rt::is_ncname(l) || p.is_some_and(|p| !rt::is_ncname(p)) {
        return Err(XdmError::new(code, format!("{name} is not a lexical QName")));
    }
    match p {
        Some("xml") => Ok((Some("xml".into()), Some(crate::plan::XML_NS.into()), l.to_string())),
        Some(p) => match ns.iter().rev().find(|(q, _)| q == p) {
            Some((_, u)) if !u.is_empty() => Ok((Some(p.to_string()), Some(u.clone()), l.to_string())),
            _ => Err(XdmError::new(unbound, format!("the prefix {p} is not bound"))),
        },
        None => {
            let u = if default { ns.iter().rev().find(|(q, _)| q.is_empty()).map(|(_, u)| u.clone()).filter(|u| !u.is_empty()) } else { None };
            Ok((None, u, l.to_string()))
        }
    }
}

/// The error a terminating xsl:message or a failed xsl:assert raises: its
/// error-code attribute's EQName, or DEFAULT when there is none or its value
/// is not a valid EQName (XSLT 3.0 §23.1: `If no error code is specified,
/// or if the effective value is not a valid EQName, the error code will
/// have local part XTMM9000'; XTMM9001 for xsl:assert, §23.2; cl plan-0666).
/// xsl:message (§23.1): its content made and the host told of it, and then the
/// transformation ended when terminate says yes; out of [`run`]'s frame (cl
/// plan-0666).
#[inline(never)]
fn message(select: &Option<Expr>, body: &[Instr], terminate: &Avt, code: &ErrorCode, temporary: bool, cx: &Cx<'_, '_>) -> R {
    let content = tell(select, body, temporary, cx)?;
    let t = avt(terminate, cx)?;
    match t.trim() {
        "yes" | "true" | "1" => Err(with_value(terminating(code, "XTMM9000", "xsl:message terminate=\"yes\"", cx)?, content, cx)),
        "no" | "false" | "0" | "" => Ok(()),
        other => Err(XdmError::new("XTDE0030", format!("terminate=\"{other}\""))),
    }
}

/// A message's content (§23.1: `the same as if a single xsl:copy-of instruction
/// with this select attribute were added to the start of the sequence
/// constructor'), its tree given to the host's [`super::Messages`] where it has
/// one. An error the content raises, or that it cannot be made a tree, `does not
/// cause the transformation to fail' (§23.1): it is told in the message's place
/// (cl plan-0740). The content is made whether a host listens or not, so what
/// [`ends_the_run`] is the run's either way.
///
/// The content is in the output state TEMPORARY says, its message's own: `an
/// instruction is evaluated in the same output state as its calling
/// instruction, except that xsl:variable, ...' (XSLT 3.0 §25.2), and
/// xsl:message is not among those (the W3C suite's result-document-1138). What
/// it writes to the principal result goes there and not into the message
/// (State::deferred, as from inside a secondary result; cl plan-0740).
#[inline(never)]
fn tell(select: &Option<Expr>, body: &[Instr], temporary: bool, cx: &Cx<'_, '_>) -> XdmResult<Option<Rc<xdm::Document>>> {
    let content = || -> XdmResult<Rc<xdm::Document>> {
        let mut b = Builder::new();
        b.set_temporary(temporary);
        b.begin_document_content();
        if let Some(e) = select {
            copy_items(&mut b, &ev(e, cx)?, true);
        }
        run(body, cx, &mut b)?;
        b.end_document_content();
        b.check()?;
        Ok(b.finish())
    };
    let depth = &cx.dynx().xsl.secondary_depth;
    depth.set(depth.get() + 1);
    let message = content();
    depth.set(depth.get() - 1);
    if let Err(e) = &message {
        if ends_the_run(e) {
            return Err(e.clone());
        }
    }
    let told = cx.dynx().xsl.messages.borrow().clone();
    let made = message.as_ref().ok().cloned();
    if let Some(told) = told {
        told(message);
    }
    Ok(made)
}

/// E, its $err:value the document node of the message CONTENT (XSLT 3.0 §8.3).
fn with_value(e: XdmError, content: Option<Rc<xdm::Document>>, cx: &Cx<'_, '_>) -> XdmError {
    let d = cx.dynx();
    if let (Some(doc), Some(a)) = (content, d.arena) {
        *d.error_value.borrow_mut() = Some((e.code.clone(), e.message.clone(), vec![Item::Node(a.alloc(doc).root_ref())]));
    }
    e
}

/// Is E no error of the content it was raised in: a limit the host set (XPath
/// 3.1 §2.3.1's XPDY0130), what this port refuses by name, or an xsl:break or
/// xsl:next-iteration on its way up to its xsl:iterate?
fn ends_the_run(e: &XdmError) -> bool {
    e.code == crate::ctx::QUOTA_CODE || e.code == crate::plan::NOT_YET || e.code == ITERATE_BREAK || e.code == ITERATE_NEXT
}

/// A failed xsl:assert's error (§23.2), or the error its error-code's
/// evaluation raised, its message sent first as xsl:message's is (an error in it
/// told, never the assertion's); out of [`run`]'s frame.
#[cold]
#[inline(never)]
fn assertion_failed(select: &Option<Expr>, body: &[Instr], code: &ErrorCode, cx: &Cx<'_, '_>) -> XdmError {
    let content = tell(select, body, true, cx).unwrap_or_else(|e| {
        if let Some(told) = cx.dynx().xsl.messages.borrow().clone() {
            told(Err(e));
        }
        None
    });
    terminating(code, "XTMM9001", "xsl:assert", cx).map_or_else(|e| e, |e| with_value(e, content, cx))
}

#[cold]
#[inline(never)]
fn terminating(code: &ErrorCode, default: &str, message: &str, cx: &Cx<'_, '_>) -> XdmResult<XdmError> {
    let Some(c) = code else { return Ok(XdmError::new(default, message)) };
    let v = avt(&c.0, cx)?;
    Ok(match computed_name(&v, &c.1, false, "XTMM9000", "XTMM9000") {
        Ok((prefix, uri, local)) => XdmError::named(xdm::QName::new(uri.as_deref(), prefix.as_deref(), &local), message),
        Err(_) => XdmError::new(default, message),
    })
}

pub(super) fn apply_sets<'d>(names: &[String], cx: &Cx<'_, 'd>, out: &mut Builder, depth: usize) -> R {
    if names.is_empty() {
        return Ok(());
    }
    if depth > 64 {
        return Err(XdmError::new("XTSE0720", "an attribute set uses itself"));
    }
    let s = sheet(cx.dynx())?;
    for n in names {
        let Some(defs) = s.attribute_sets.get(n) else {
            return Err(XdmError::new("XTSE0710", format!("no attribute set {n}")));
        };
        for (uses, body) in defs {
            apply_sets(uses, cx, out, depth + 1)?;
            // an attribute set's attributes are evaluated with no local
            // variables in scope
            let frame = Frame::new(cx.dynx());
            let inner = Cx::new(cx.focus.clone(), &frame);
            run(body, &inner, out)?;
        }
    }
    Ok(())
}

/// The start of xsl:copy's copy of the element N.
pub(super) fn start_copy(out: &mut Builder, n: NodeRef<'_>, ns: CopyNs) {
    rt::copy_shallow(out, n, ns.copied);
    if !ns.inherit {
        out.not_inherited();
    }
}

/// A literal result element's start: its namespaces, its attribute sets'
/// attributes and its own.
pub(super) fn start_literal<'d>(le: &LiteralElement, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    out.start_element(le.name.qname());
    if !le.inherit {
        out.not_inherited();
    }
    for (p, u) in &le.namespaces {
        out.namespace(p, u);
    }
    apply_sets(&le.sets, cx, out, 0)?;
    for (q, a) in &le.attrs {
        let v = avt(a, cx)?;
        out.attribute(q.qname(), &v);
    }
    Ok(())
}

/// The name an xsl:element computes (XSLT 3.0 §11.2).
pub(super) fn element_name<'d>(name: &Avt, namespace: &Option<Avt>, ns: &Namespaces, cx: &Cx<'_, 'd>) -> XdmResult<QName> {
    let n = avt(name, cx)?;
    Ok(match opt_avt(namespace, cx)? {
        Some(u) => {
            // the namespace attribute's URI wins: the prefix is
            // only a prefix (§11.2), bound or not
            let n = n.trim();
            let (p, l) = match n.split_once(':') {
                Some((p, l)) if rt::is_ncname(p) && rt::is_ncname(l) => (Some(p.to_string()), l.to_string()),
                None if rt::is_ncname(n) => (None, n.to_string()),
                _ => return Err(XdmError::new("XTDE0820", format!("{n} is not a lexical QName"))),
            };
            if u == crate::xqeval::XMLNS_NS || p.as_deref() == Some("xmlns") {
                return Err(XdmError::new("XTDE0835", "xsl:element in the xmlns namespace"));
            }
            if u.is_empty() {
                QName::new(None, None, &l)
            } else {
                QName::new(Some(&u), p.as_deref(), &l)
            }
        }
        None => {
            let (p, u, l) = computed_name(&n, ns, true, "XTDE0820", "XTDE0830")?;
            QName::new(u.as_deref(), p.as_deref().filter(|_| u.is_some()), &l)
        }
    })
}

/// OUT's finished part written, where it is the principal result and the
/// host takes it in parts (cl plan-0699).
pub(super) fn part(d: &Dyn<'_>, out: &mut Builder) -> R {
    let f = match &*d.xsl.parts.borrow() {
        Some((at, f)) if *at == out as *const Builder as usize => Rc::clone(f),
        _ => return Ok(()),
    };
    f(d, out)
}

pub(super) fn instr<'d>(i: &Instr, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    let d = cx.dynx();
    match i {
        Instr::Text(s) => {
            out.text(s);
        }
        Instr::Tvt(a) => {
            let mut s = String::new();
            for p in &a.0 {
                match p {
                    AvtPart::Lit(t) => s.push_str(t),
                    AvtPart::Expr(e) | AvtPart::First(e) => s.push_str(&simple(ev(e, cx)?, " ")?),
                }
            }
            out.text(&s);
        }
        Instr::ValueOf { select, body, separator, compat } => {
            let sep = opt_avt(separator, cx)?;
            let s = if *compat && select.is_some() && separator.is_none() {
                let v = ev(select.as_ref().expect("a select"), cx)?;
                match v.first() {
                    Some(i) => rt::simple_content(std::slice::from_ref(i), "")?,
                    None => String::new(),
                }
            } else {
                content_string(select, body, sep.as_deref(), cx)?
            };
            out.text(&s);
        }
        Instr::DisableEscaping(inner) => {
            let was = out.disables_escaping();
            out.set_disable_escaping(true);
            let r = instr(inner, cx, out);
            out.set_disable_escaping(was);
            r?;
        }
        Instr::Sequence(e) => push_items(out, &ev(e, cx)?),
        Instr::Literal(le) => {
            start_literal(le, cx, out)?;
            run(&le.body, cx, out)?;
            out.end_element();
        }
        Instr::Element { name, namespace, ns, sets, body, inherit } => {
            let q = element_name(name, namespace, ns, cx)?;
            out.start_element(q);
            if !inherit {
                out.not_inherited();
            }
            apply_sets(sets, cx, out, 0)?;
            run(body, cx, out)?;
            out.end_element();
        }
        Instr::Attribute { name, namespace, ns, select, separator, body } => {
            let n = avt(name, cx)?;
            let q = match opt_avt(namespace, cx)? {
                Some(u) => rt::attribute_name_ns(n.trim(), &u)?,
                None => {
                    let (p, u, l) = computed_name(&n, ns, false, "XTDE0850", "XTDE0860")?;
                    QName::new(u.as_deref(), p.as_deref().filter(|_| u.is_some()), &l)
                }
            };
            if q.namespace.is_none() && &*q.local == "xmlns" {
                return Err(XdmError::new("XTDE0855", "xsl:attribute named xmlns"));
            }
            let sep = opt_avt(separator, cx)?;
            let v = content_string(select, body, sep.as_deref(), cx)?;
            out.attribute(q, &v);
        }
        Instr::Comment { select, body } => {
            let v = content_string(select, body, Some(" "), cx)?;
            out.comment(&rt::comment_text(&v));
        }
        Instr::Pi { name, select, body } => {
            let n = avt(name, cx)?;
            let v = content_string(select, body, Some(" "), cx)?;
            rt::xsl_processing_instruction(out, n.trim(), &v)?;
        }
        Instr::Namespace { name, select, body } => {
            let n = avt(name, cx)?;
            let v = content_string(select, body, Some(" "), cx)?;
            if out.at_sequence_top() {
                let p = n.trim();
                if !p.is_empty() && (p == "xmlns" || !rt::is_ncname(p)) {
                    return Err(XdmError::new("XTDE0920", format!("xsl:namespace: `{p}` is not an NCName")));
                }
                if v.is_empty() {
                    return Err(XdmError::new("XTDE0930", "xsl:namespace: a zero-length URI"));
                }
                out.namespace(p, &v);
            } else {
                rt::xsl_namespace(out, n.trim(), &v)?;
            }
        }
        Instr::Document { body, base } => {
            let opened = out.start_document();
            out.begin_document_content();
            run(body, cx, out)?;
            out.end_document_content();
            if opened {
                if let Some(b) = base {
                    let _ = b;
                }
                out.end_document();
            }
        }
        Instr::Copy { select, body, copy_namespaces, sets } => {
            let item = match select {
                Some(e) => {
                    let v = ev(e, cx)?;
                    match v.len() {
                        0 => return Ok(()),
                        1 => v.into_iter().next().expect("one"),
                        _ => return Err(XdmError::new("XTTE3180", "xsl:copy select gives more than one item")),
                    }
                }
                None => cx.focus.context_item().map_err(|_| XdmError::new("XTTE0945", "xsl:copy with no context item"))?.clone(),
            };
            match &item {
                Item::Node(n) => match n.kind() {
                    NodeKind::Element => {
                        start_copy(out, *n, *copy_namespaces);
                        let inner = cx.with_focus(Focus { item: Some(item.clone()), position: 1, size: 1 });
                        apply_sets(sets, &inner, out, 0)?;
                        run(body, &inner, out)?;
                        out.end_element();
                    }
                    NodeKind::Document => {
                        let inner = cx.with_focus(Focus { item: Some(item.clone()), position: 1, size: 1 });
                        let opened = out.start_document_of(*n);
                        out.begin_document_content();
                        run(body, &inner, out)?;
                        out.end_document_content();
                        if opened {
                            out.end_document();
                        }
                    }
                    _ => {
                        if out.at_sequence_top() {
                            let mut b = Builder::new();
                            b.set_sequence_mode(true);
                            rt::copy_node(&mut b, *n);
                            let items = b.finish_items(arena(d)?, None)?;
                            push_items(out, &items);
                        } else {
                            rt::copy_node(out, *n);
                        }
                    }
                },
                other => push_items(out, std::slice::from_ref(other)),
            }
        }
        Instr::CopyOf { select, copy_namespaces } => copy_items(out, &ev(select, cx)?, *copy_namespaces),
        Instr::If(t, body) => {
            if ebv(t, cx)? {
                run(body, cx, out)?;
            }
        }
        Instr::Choose(whens, otherwise) => {
            for (t, body) in whens {
                if ebv(t, cx)? {
                    return run(body, cx, out);
                }
            }
            if let Some(o) = otherwise {
                run(o, cx, out)?;
            }
        }
        Instr::ForEach { select, sorts, body } => {
            let items = ev(select, cx)?;
            let items = if sorts.is_empty() { items } else { sort(items, sorts, cx)? };
            let size = items.len();
            let saved = d.xsl.rule.replace(None);
            let r = (|| {
                for (k, it) in items.into_iter().enumerate() {
                    d.meter.step()?;
                    run(body, &cx.with_focus(Focus { item: Some(it), position: k + 1, size }), out)?;
                }
                Ok(())
            })();
            *d.xsl.rule.borrow_mut() = saved;
            r?;
        }
        Instr::ForEachGroup { select, by, composite, collation, sorts, body } => for_each_group(select, by, *composite, collation, sorts, body, cx, out)?,
        Instr::Let { value: v, ty, body } => {
            let val = value(v, ty, cx)?;
            cx.bind(val, || run(body, cx, out))?;
        }
        Instr::ApplyTemplates { select, mode, params, sorts } => {
            let items = match select {
                Some(e) => ev(e, cx)?,
                None => match cx.focus.item.as_ref() {
                    Some(Item::Node(n)) => n.children().map(Item::Node).collect(),
                    Some(_) => return Err(XdmError::new("XTTE0510", "xsl:apply-templates with no select: the context item is not a node")),
                    None => return Err(XdmError::new("XTDE0510", "xsl:apply-templates with no select: no context item")),
                },
            };
            let items = if sorts.is_empty() { items } else { sort(items, sorts, cx)? };
            let m = match mode {
                ModeRef::Named(m) => *m,
                ModeRef::Current => d.xsl.mode.get(),
            };
            let (ps, tunnel) = with_params(params, cx)?;
            apply(m, items, &ps, tunnel, cx, out)?;
        }
        Instr::CallTemplate { template, params } => {
            context_required(*template, &cx.focus, cx)?;
            let (ps, tunnel) = with_params(params, cx)?;
            invoke(*template, cx.focus.clone(), &ps, tunnel, cx, out)?;
        }
        Instr::ApplyImports { params } | Instr::NextMatch { params } => {
            let Some(ctx) = d.xsl.rule.borrow().clone() else {
                return Err(XdmError::new("XTDE0560", "xsl:apply-imports or xsl:next-match with no current template rule"));
            };
            let (ps, tunnel) = with_params(params, cx)?;
            let focus = Focus { item: Some(ctx.item.clone()), position: cx.focus.position, size: cx.focus.size };
            if matches!(i, Instr::NextMatch { .. }) {
                apply_one(ctx.mode, focus, ctx.index + 1, None, &ps, tunnel, cx, out)?;
            } else {
                apply_one(ctx.mode, focus, 0, Some(ctx.precedence), &ps, tunnel, cx, out)?;
            }
        }
        Instr::Number(n) => {
            let s = number(n, cx)?;
            out.text(&s);
        }
        Instr::Message { select, body, terminate, code } => message(select, body, terminate, code, out.is_temporary(), cx)?,
        Instr::ResultDocument { href, format, attrs, maps, ns, body } => {
            if out.is_temporary() {
                return Err(XdmError::new("XTDE1480", "xsl:result-document in temporary output state"));
            }
            let href = opt_avt(href, cx)?.unwrap_or_default();
            let s = sheet(d)?;
            let named = opt_avt(format, cx)?;
            let mut params = match named.clone() {
                Some(f) => {
                    let (_, u, l) = computed_name(&f, ns, false, "XTDE1460", "XTDE1460")?;
                    let key = match u {
                        Some(u) => format!("Q{{{u}}}{l}"),
                        None => l,
                    };
                    s.outputs.get(&key).cloned().ok_or_else(|| XdmError::new("XTDE1460", format!("no xsl:output named {key}")))?
                }
                None => s.output.clone(),
            };
            let mut pairs = Vec::new();
            for (k, a) in attrs {
                pairs.push((k.clone(), super::compile::expanded(k, avt(a, cx)?, ns)?));
            }
            if !pairs.is_empty() {
                params = super::compile::override_params(&params, &pairs)?;
            }
            // its own character maps over the output definition's
            for m in maps {
                for (c, to) in s.character_maps.get(m).into_iter().flatten() {
                    params.character_map.retain(|(x, _)| x != c);
                    params.character_map.push((*c, to.clone()));
                }
            }
            {
                let mut hrefs = d.xsl.hrefs.borrow_mut();
                if hrefs.contains(&href) {
                    return Err(XdmError::new("XTDE1490", format!("two results at {href:?}")));
                }
                hrefs.push(href.clone());
            }
            let declared = format.is_some() || attrs.iter().any(|(k, _)| k == "method") || s.method_declared;
            if href.is_empty() {
                if d.xsl.secondary_depth.get() == 0 && !out.is_empty() {
                    return Err(XdmError::new("XTDE1490", "xsl:result-document writes to the principal result, which has been written to: two results at one URI"));
                }
                d.xsl.method_by_default.set(!declared);
                let separator = params.item_separator.clone();
                *d.xsl.output.borrow_mut() = Some(params);
                if d.xsl.secondary_depth.get() > 0 {
                    // the principal result, from inside a secondary one
                    let mut b = d.xsl.deferred.borrow_mut().take().unwrap_or_default();
                    b.set_item_separator(separator.as_deref());
                    let r = run(body, cx, &mut b);
                    *d.xsl.deferred.borrow_mut() = Some(b);
                    r?;
                } else {
                    out.set_item_separator(separator.as_deref());
                    run(body, cx, out)?;
                    out.seal();
                }
            } else {
                let mut b = Builder::new();
                b.set_item_separator(params.item_separator.as_deref());
                d.xsl.secondary_depth.set(d.xsl.secondary_depth.get() + 1);
                let r = run(body, cx, &mut b);
                d.xsl.secondary_depth.set(d.xsl.secondary_depth.get() - 1);
                r?;
                b.check()?;
                let doc = b.finish();
                if !declared {
                    params.method = super::transform::default_method(&doc).to_string();
                }
                // its completion, the moment it is closed (cl plan-0730):
                // after its last node, before anything after the instruction
                let told = d.xsl.completed.borrow().clone();
                if let Some(t) = told {
                    let c = xdm::events::Complete { href: href.clone(), output: named, method: params.method.clone(), events: xdm::events::count(&doc), bytes: None };
                    (t.borrow_mut())(&c, &doc);
                }
                d.xsl.secondary.borrow_mut().push((href, doc, params));
            }
        }
        Instr::AnalyzeString { select, regex, flags, matching, non_matching } => {
            let input = ev(select, cx)?;
            let re = avt(regex, cx)?;
            let fl = avt(flags, cx)?;
            let segs = xdm::regex::analyze_string(&input, &re, &fl)?;
            let size = segs.len();
            let saved = d.xsl.rule.replace(None);
            let r = (|| {
                for (k, s) in segs.into_iter().enumerate() {
                    let focus = Focus { item: Some(Item::Atomic(AtomicValue::string(&s.text))), position: k + 1, size };
                    if s.matched {
                        let _g = xdm::regex::captures_scope(s.groups);
                        run(matching, &cx.with_focus(focus), out)?;
                    } else {
                        let _g = xdm::regex::captures_cleared();
                        run(non_matching, &cx.with_focus(focus), out)?;
                    }
                }
                Ok(())
            })();
            *d.xsl.rule.borrow_mut() = saved;
            r?;
        }
        Instr::Try { body, catches } => attempt(catches, cx, out, &mut |b| run(body, cx, b))?,
        Instr::Iterate { select, params, body, completion, names } => {
            let items = ev(select, cx)?;
            let base = cx.frame.locals.borrow().len();
            let r = (|| {
                for (v, ty) in params {
                    // an xsl:iterate parameter with no select and no content
                    // whose type the empty sequence does not satisfy is
                    // implicitly mandatory, which XSLT 3.0 makes a static
                    // error (XTSE3520), here met when it is evaluated (cl
                    // plan-0666)
                    let val = value(v, ty, cx).map_err(|e| iterate_mandatory(e, v))?;
                    cx.frame.locals.borrow_mut().push(val);
                }
                let size = items.len();
                for (k, it) in items.into_iter().enumerate() {
                    d.meter.step()?;
                    let inner = cx.with_focus(Focus { item: Some(it), position: k + 1, size });
                    match run(body, &inner, out) {
                        Ok(()) => {}
                        Err(e) if e.code == ITERATE_NEXT => {
                            let updates = std::mem::take(&mut *d.xsl.iterate_params.borrow_mut());
                            for (n, v) in updates {
                                let j = names.iter().position(|x| *x == n).ok_or_else(|| XdmError::new("XTSE3130", format!("xsl:next-iteration names no parameter {n}")))?;
                                let v = match &params[j].1 {
                                    Some(t) => as_xslt(coerce(v, t, "an xsl:iterate parameter", d), "XTTE0590")?,
                                    None => v,
                                };
                                cx.frame.locals.borrow_mut()[base + j] = v;
                            }
                        }
                        Err(e) if e.code == ITERATE_BREAK => return Ok(true),
                        Err(e) => return Err(e),
                    }
                }
                Ok(false)
            })();
            let r = match r {
                Ok(false) => run(completion, &cx.with_focus(Focus::absent()), out),
                Ok(true) => Ok(()),
                Err(e) => Err(e),
            };
            cx.frame.locals.borrow_mut().truncate(base);
            r?;
        }
        Instr::NextIteration { params } => {
            let mut vals = Vec::new();
            for p in params {
                vals.push((p.name.clone(), value(&p.value, &p.ty, cx)?));
            }
            *d.xsl.iterate_params.borrow_mut() = vals;
            return Err(XdmError::new(ITERATE_NEXT, "xsl:next-iteration"));
        }
        Instr::Break { select, body } => {
            match select {
                Some(e) => push_items(out, &ev(e, cx)?),
                None => run(body, cx, out)?,
            }
            return Err(XdmError::new(ITERATE_BREAK, "xsl:break"));
        }
        // xsl:where-populated's content, and below the conditional's (a
        // sequence constructor with xsl:on-empty or xsl:on-non-empty), in
        // the caller's output state: XSLT 3.0 §25.2 makes neither temporary,
        // so disable-output-escaping keeps its mark there (§26.2) and
        // xsl:result-document is allowed (cl plan-0637, decision 1086)
        Instr::WherePopulated(body) => where_populated(cx, out, &mut |b| run(body, cx, b))?,
        Instr::Conditional(parts) => conditional(parts, cx, out, &mut |i, b| instr(i, cx, b))?,
        Instr::Map(body) => {
            let items = seq_ctor(body, cx)?;
            let mut m = rt::XMap::default();
            // each key's same-key class to the entries in it (cl plan-0600):
            // a key is compared with the keys of its class alone, not with
            // every key so far (XT-Speedo's map-wordmap1-1, 76x CL)
            let mut classes: std::collections::HashMap<rt::KeyClass, Vec<usize>> = std::collections::HashMap::new();
            for it in items {
                let Item::Map(e) = it else { return Err(XdmError::new("XTTE3375", "xsl:map: an item that is not a map")) };
                for (k, v) in e.entries.iter() {
                    let class = classes.entry(rt::key_class(k)).or_default();
                    if class.iter().any(|&i| rt::same_key(&m.entries[i].0, k)) {
                        return Err(XdmError::new("XTDE3365", "xsl:map: a key twice"));
                    }
                    class.push(m.entries.len());
                    m.entries.push((k.clone(), v.clone()));
                }
            }
            push_items(out, &[rt::map_item(m)]);
        }
        Instr::MapEntry { key, select, body } => {
            let k = crate::funcs::atomize(ev(key, cx)?)?;
            let [Item::Atomic(k)] = k.as_slice() else { return Err(XdmError::new("XTTE3375", "xsl:map-entry: the key is not one atomic value")) };
            let v = match select {
                Some(e) => ev(e, cx)?,
                None => seq_ctor(body, cx)?,
            };
            let mut m = rt::XMap::default();
            m.entries.push((k.clone(), v));
            push_items(out, &[rt::map_item(m)]);
        }
        Instr::PerformSort { select, sorts, body } => {
            let items = match select {
                Some(e) => ev(e, cx)?,
                None => seq_ctor(body, cx)?,
            };
            push_items(out, &sort(items, sorts, cx)?);
        }
        Instr::SourceDocument { href, body, base, streamable } => {
            let h = avt(href, cx)?;
            // a document declared streamable is read as a stream (cl
            // plan-0699), but for one this evaluation already has a tree of
            if *streamable && super::streamed::refuses(&*sheet(d)?, d).is_none() {
                if let Some((input, uri)) = open(&h, base, cx) {
                    return super::streamed::source_document(input, &uri, body, cx, out);
                }
            }
            let doc = load(&h, Some(base), cx)?;
            run(body, &cx.with_focus(Focus::of_node(doc.root_ref())), out)?;
        }
        Instr::Assert { test, select, body, code } => {
            if !ebv(test, cx)? {
                return Err(assertion_failed(select, body, code, cx));
            }
        }
        Instr::Evaluate(e) => {
            if d.xsl.evaluate_enabled.get() {
                super::transform::evaluate(e, cx, out)?
            } else if let Some(fb) = &e.fallback {
                run(fb, cx, out)?
            } else {
                return Err(XdmError::new("XTDE3175", "xsl:evaluate is disabled"));
            }
        }
        Instr::Merge(m) => merge(m, cx, out)?,
        Instr::Block(v) => run(v, cx, out)?,
        Instr::Fail(code, message) => return Err(XdmError::new(code, message.clone())),
    }
    Ok(())
}

/// What BODY writes, as a sequence, in the output state TEMPORARY says.
pub(super) fn collect<'d>(temporary: bool, cx: &Cx<'_, 'd>, body: &mut dyn FnMut(&mut Builder) -> R) -> XdmResult<Seq<'d>> {
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    b.set_temporary(temporary);
    body(&mut b)?;
    b.finish_items(arena(cx.dynx())?, None)
}

/// xsl:try, its content BODY's (§8.3).
pub(super) fn attempt<'d>(catches: &[Catch], cx: &Cx<'_, 'd>, out: &mut Builder, body: &mut dyn FnMut(&mut Builder) -> R) -> R {
    let d = cx.dynx();
    let wrote;
    let r = {
        let mut b = Builder::new();
        b.set_sequence_mode(true);
        b.set_temporary(out.is_temporary());
        let r = body(&mut b);
        wrote = b.has_written();
        r.and_then(|_| b.finish_items(arena(d)?, None))
    };
    match r {
        Ok(items) => push_items(out, &items),
        // what the body wrote before it is not carried up (cl plan-0727)
        Err(e) if e.code == ITERATE_BREAK && wrote => {
            xdm::notice::met(xdm::notice::BREAK_IN_TRY);
            return Err(e);
        }
        Err(e) if e.code == ITERATE_BREAK || e.code == ITERATE_NEXT || e.code == crate::plan::NOT_YET => return Err(e),
        // a circularity has no instruction whose evaluation raised
        // it, `the result of any attempt to catch the error using an
        // xsl:try instruction is therefore implementation-dependent'
        // (XSLT 3.0, XTDE0640): not caught here, as the CL engine
        // does not catch it (cl plan-0666)
        Err(e) if e.code == "XTDE0640" && e.name.is_none() => return Err(e),
        Err(e) => {
            let name = error_name(&e);
            let uri = name.namespace.as_deref().unwrap_or("");
            let Some((_, handler)) = catches.iter().find(|(tests, _)| tests.iter().any(|(u, l)| u.as_deref().is_none_or(|u| u == uri) && l.as_deref().is_none_or(|l| l == &*name.local))) else {
                return Err(e);
            };
            // what fn:error was given, or the message's document
            let value = match d.error_value.borrow_mut().take() {
                Some((c, m, v)) if c == e.code && m == e.message => v,
                _ => Vec::new(),
            };
            let vals: Vec<Seq<'d>> = vec![vec![Item::Atomic(AtomicValue::QName(name))], rt::string(&e.message), value, Vec::new(), Vec::new(), Vec::new()];
            let base = cx.frame.locals.borrow().len();
            cx.frame.locals.borrow_mut().extend(vals);
            let r = run(handler, cx, out);
            cx.frame.locals.borrow_mut().truncate(base);
            r?;
        }
    }
    Ok(())
}

/// xsl:where-populated, its content BODY's (§8.4.1).
pub(super) fn where_populated<'d>(cx: &Cx<'_, 'd>, out: &mut Builder, body: &mut dyn FnMut(&mut Builder) -> R) -> R {
    let items = collect(out.is_temporary(), cx, body)?;
    let kept: Seq<'d> = items.into_iter().filter(populated).collect();
    push_items(out, &kept);
    Ok(())
}

/// A constructor holding xsl:on-empty or xsl:on-non-empty (§8.4.4), each of
/// its instructions evaluated by ONE.
pub(super) fn conditional<'d>(parts: &[(u8, Instr)], cx: &Cx<'_, 'd>, out: &mut Builder, one: &mut dyn FnMut(&Instr, &mut Builder) -> R) -> R {
    let mut result: Seq<'d> = Vec::new();
    let mut pending: Vec<&Instr> = Vec::new();
    let mut nonempty = false;
    let mut on_empty: Vec<&Instr> = Vec::new();
    for (class, x) in parts {
        match class {
            0 => {
                for item in collect(out.is_temporary(), cx, &mut |b| one(x, b))? {
                    if !nonempty && !rt::is_vacuous(&item) {
                        for p in std::mem::take(&mut pending) {
                            result.extend(collect(out.is_temporary(), cx, &mut |b| one(p, b))?);
                        }
                        nonempty = true;
                    }
                    result.push(item);
                }
            }
            1 => {
                if nonempty {
                    result.extend(collect(out.is_temporary(), cx, &mut |b| one(x, b))?);
                } else {
                    pending.push(x);
                }
            }
            _ => on_empty.push(x),
        }
    }
    if !nonempty {
        result.clear();
        for x in on_empty {
            result.extend(collect(out.is_temporary(), cx, &mut |b| one(x, b))?);
        }
    }
    push_items(out, &result);
    Ok(())
}

/// xsl:where-populated's test (§8.4.1): an item that is not empty.
fn populated(i: &Item<'_>) -> bool {
    match i {
        Item::Node(n) => match n.kind() {
            NodeKind::Document | NodeKind::Element => n.children().next().is_some(),
            _ => !n.string_value().is_empty(),
        },
        Item::Atomic(a) => !a.string_value().is_empty(),
        Item::Array(a) => a.iter().any(|m| m.iter().any(populated)),
        _ => true,
    }
}

/// E's name: fn:error's, xsl:message's or xsl:assert's own (XSLT 3.0 §8.3,
/// F&O 3.1 §3.1.1), or a code of the standard errors' namespace.
fn error_name(e: &XdmError) -> QName {
    match &e.name {
        Some(n) => QName { namespace: n.namespace.clone().filter(|u| !u.is_empty()), ..(**n).clone() },
        None => QName::new(Some(crate::xqeval::ERR_NS), Some("err"), &e.code),
    }
}

/// The with-params evaluated in CX: (name, value) for the non-tunnel ones,
/// and the tunnel parameters in force with the new ones over them.
#[allow(clippy::type_complexity)]
pub(super) fn with_params<'d>(params: &[WithParam], cx: &Cx<'_, 'd>) -> XdmResult<(Vec<(String, Seq<'d>)>, Rc<Vec<(String, Seq<'d>)>>)> {
    let d = cx.dynx();
    let mut ps = Vec::new();
    let mut tunnel: Option<Vec<(String, Seq<'d>)>> = None;
    for p in params {
        let v = value(&p.value, &p.ty, cx)?;
        if p.tunnel {
            let t = tunnel.get_or_insert_with(|| d.xsl.tunnel.borrow().as_ref().clone());
            t.retain(|(n, _)| *n != p.name);
            t.push((p.name.clone(), v));
        } else {
            ps.push((p.name.clone(), v));
        }
    }
    let tunnel = match tunnel {
        Some(t) => Rc::new(t),
        None => Rc::clone(&d.xsl.tunnel.borrow()),
    };
    Ok((ps, tunnel))
}

/// Template T invoked with FOCUS: its parameters bound (supplied, else
/// their defaults; XTDE0700 for a required one not supplied), its body run
/// in a frame of its own — one level of the evaluation's recursion
/// (crate::ctx::Recursion; cl plan-0627: a rule apply_one chose,
/// xsl:call-template, xsl:next-match, xsl:apply-imports).
pub fn invoke<'d>(t: usize, focus: Focus<'d>, params: &[(String, Seq<'d>)], tunnel: Rc<Vec<(String, Seq<'d>)>>, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    invoke_with(t, focus, params, tunnel, cx, out, &mut |body, inner, out| run(body, inner, out))
}

/// [`invoke`], its body evaluated by BODY (cl plan-0699: a streamed node's,
/// super::streamed).
#[inline(always)]
#[allow(clippy::type_complexity)]
pub(super) fn invoke_with<'d, B: FnMut(&[Instr], &Cx<'_, 'd>, &mut Builder) -> R>(t: usize, focus: Focus<'d>, params: &[(String, Seq<'d>)], tunnel: Rc<Vec<(String, Seq<'d>)>>, cx: &Cx<'_, 'd>, out: &mut Builder, body: &mut B) -> R {
    let d = cx.dynx();
    let s = sheet(d)?;
    let tpl = &s.templates[t];
    let _level = d.descend(|| match &tpl.name {
        Some(n) => format!("the template {n}"),
        None => format!("template rule {t}"),
    })?;
    let frame = Frame::new(d);
    let inner = Cx::new(focus, &frame);
    let prev = d.xsl.tunnel.replace(Rc::clone(&tunnel));
    // the current merge group is absent in a template the action invokes
    // (§15.6, as the engine reads it)
    let saved_merge = d.xsl.merge.replace(None);
    let r = (|| {
        for p in &tpl.params {
            let supplied = if p.tunnel { tunnel.iter().find(|(n, _)| *n == p.name).map(|(_, v)| v.clone()) } else { params.iter().find(|(n, _)| *n == p.name).map(|(_, v)| v.clone()) };
            let v = bind_param(p, supplied, &inner)?;
            frame.locals.borrow_mut().push(v);
        }
        match &tpl.ty {
            Some(ty) => {
                let mut b = Builder::new();
                b.set_sequence_mode(true);
                b.set_temporary(out.is_temporary());
                body(&tpl.body, &inner, &mut b)?;
                let v = b.finish_items(arena(d)?, None)?;
                let v = template_result(v, ty, d)?;
                push_items(out, &v);
                Ok(())
            }
            None => body(&tpl.body, &inner, out),
        }
    })();
    *d.xsl.tunnel.borrow_mut() = prev;
    *d.xsl.merge.borrow_mut() = saved_merge;
    r
}

/// Does PATTERN match ITEM? In a frame of no template, current() ITEM.
pub fn matches<'d>(p: &Pattern, item: &Item<'d>, d: &Dyn<'d>) -> XdmResult<bool> {
    xdm::metered::tried();
    let frame = Frame::new(d);
    let cx = Cx::new(Focus { item: Some(item.clone()), position: 1, size: 1 }, &frame);
    let prev = d.xsl.current.replace(Some(item.clone()));
    let r = p.matches(item, &cx);
    *d.xsl.current.borrow_mut() = prev;
    r
}

/// xsl:apply-templates: each item of ITEMS, in MODE.
pub fn apply<'d>(mode: usize, items: Seq<'d>, params: &[(String, Seq<'d>)], tunnel: Rc<Vec<(String, Seq<'d>)>>, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    let size = items.len();
    for (k, it) in items.into_iter().enumerate() {
        apply_one(mode, Focus { item: Some(it), position: k + 1, size }, 0, None, params, Rc::clone(&tunnel), cx, out)?;
    }
    Ok(())
}

/// The first rule of M, in conflict-resolution order, that matches ITEM.
pub(super) fn best_rule<'d>(m: &Mode, item: &Item<'d>, start: usize, below: Option<usize>, d: &Dyn<'d>) -> XdmResult<Option<usize>> {
    // only the rules the mode's index files where the item can be met, in
    // conflict-resolution order (cl plan-0645)
    for idx in Candidates::new(m.index.lists(item), start) {
        let r = &m.rules[idx];
        if below.is_some_and(|p| r.precedence >= p) {
            continue;
        }
        if matches(&r.pattern, item, d)? {
            // on-multiple-match="fail" (§6.6.1): another rule of the same
            // precedence and priority matching too is XTDE0540
            if m.fail_on_multiple {
                for o in m.rules.iter().skip(idx + 1) {
                    if o.precedence != r.precedence || o.priority != r.priority {
                        break;
                    }
                    if o.template != r.template && matches(&o.pattern, item, d)? {
                        return Err(XdmError::new("XTDE0540", "more than one template rule matches, and the mode says fail"));
                    }
                }
            }
            return Ok(Some(idx));
        }
    }
    Ok(None)
}

/// The best rule of MODE for FOCUS's item from position START (below
/// precedence BELOW, for xsl:apply-imports), else the built-in rule.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_one<'d>(mode: usize, focus: Focus<'d>, start: usize, below: Option<usize>, params: &[(String, Seq<'d>)], tunnel: Rc<Vec<(String, Seq<'d>)>>, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    let d = cx.dynx();
    let s = sheet(d)?;
    let item = focus.context_item()?.clone();
    let m = &s.modes[mode];
    if let Some(idx) = best_rule(m, &item, start, below, d)? {
        let r = &m.rules[idx];
        let prev_rule = d.xsl.rule.replace(Some(RuleCtx { mode, index: idx, precedence: r.precedence, item: item.clone() }));
        let prev_mode = d.xsl.mode.replace(mode);
        let res = invoke(r.template, focus, params, tunnel, cx, out);
        *d.xsl.rule.borrow_mut() = prev_rule;
        d.xsl.mode.set(prev_mode);
        return res;
    }
    // the built-in rule, which recurses in the same mode with the same
    // parameters (§6.7)
    let policy = m.on_no_match;
    match &item {
        Item::Map(_) | Item::Array(_) => match policy {
            // an array's members are to be applied to (XSLT 3.0 §6.7.5)
            OnNoMatch::DeepSkip | OnNoMatch::ShallowSkip => {
                if policy == OnNoMatch::ShallowSkip && matches!(&item, Item::Array(a) if !a.is_empty()) {
                    xdm::notice::met(xdm::notice::ARRAY_SKIPPED);
                }
                Ok(())
            }
            OnNoMatch::Fail => Err(XdmError::new("XTDE0555", "no template matched, and the mode says fail")),
            OnNoMatch::TextOnlyCopy | OnNoMatch::Default => Err(XdmError::new("FOTY0013", "a map or an array has no string value")),
            _ => {
                push_items(out, std::slice::from_ref(&item));
                Ok(())
            }
        },
        _ => {
            // the built-in rule's descent over the children, a level of the
            // recursion as a template's body is (cl plan-0627)
            let _level = d.descend(|| "the built-in template rule".to_string())?;
            let prev_mode = d.xsl.mode.replace(mode);
            let r = rt::builtin_rule(&focus, out, policy, |kids, o| apply(mode, kids.to_vec(), params, Rc::clone(&tunnel), cx, o));
            d.xsl.mode.set(prev_mode);
            r
        }
    }
}

const CODEPOINT: &str = "http://www.w3.org/2005/xpath-functions/collation/codepoint";

/// S as a string whose code point order is collation C's order: its UCA
/// sort key, each weight two characters of plane 1 (twelve bits each), so
/// the kernel's sort compares collated keys by code point.
fn collated(s: &str, c: &xdm::collation::Collation) -> String {
    let mut out = String::new();
    for w in xdm::collation::sort_key(s, c) {
        out.push(char::from_u32(0x10000 + ((w >> 12) & 0xfff)).expect("plane 1"));
        out.push(char::from_u32(0x10000 + (w & 0xfff)).expect("plane 1"));
    }
    out
}

/// The collation of an xsl:sort with no collation attribute (§13.1.3: `in
/// the absence of a collation attribute, these attributes provide input to
/// an implementation-defined algorithm'), as the engine's
/// SORT-KEY-COMPARE-UNDER-SPEC chooses it: case-order given, the UCA at
/// tertiary strength with that case first (a tie at secondary strength
/// broken by case); lang alone, the UCA at secondary strength (`lang' is
/// read and, with no tailoring carried, root's order). Neither, none: the
/// codepoint order. Under the BROWSER profile (cl plan-0628) a sort with no
/// [xsl:]default-collation in scope compares as Blink and WebKit do,
/// whatever lang says: ICU's "en" at tertiary strength, normalized, upper
/// case first unless case-order="lower-first" (xslt_unicode_sort.cc,
/// XSLTUnicodeSort.cpp; libxslt's precomp leaves lower_first 0).
fn sort_collation(case_order: Option<&str>, lang: bool, browser: bool) -> Option<xdm::collation::Collation> {
    let uca = |strength: u8, case_first: Option<bool>, normalization: bool| {
        xdm::collation::Collation::Uca(xdm::collation::Uca { strength, alternate: xdm::collation::Alternate::NonIgnorable, max_variable: xdm::collation::MaxVariable::Punct, case_first, case_level: false, numeric: false, backwards: false, normalization })
    };
    match case_order.map(str::trim) {
        _ if browser => Some(uca(3, Some(case_order.map(str::trim) != Some("lower-first")), true)),
        Some(c) => Some(uca(3, Some(c == "upper-first"), false)),
        None if lang => Some(uca(2, None, false)),
        None => None,
    }
}

/// ITEMS sorted by SORTS (§13): the kernel's sort over keys evaluated here.
pub fn sort<'d>(items: Seq<'d>, sorts: &[Sort], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let mut specs = Vec::new();
    for s in sorts {
        let order = avt(&s.order, cx)?;
        let descending = match order.trim() {
            "descending" => true,
            "ascending" | "" => false,
            o => return Err(XdmError::new("XTDE0030", format!("order=\"{o}\""))),
        };
        let data_type = match opt_avt(&s.data_type, cx)?.as_deref().map(str::trim) {
            Some("number") => rt::SortDataType::Number,
            Some("text") => rt::SortDataType::Text,
            None => rt::SortDataType::ByType,
            Some(o) if o.contains(':') => rt::SortDataType::ByType,
            Some(o) => return Err(XdmError::new("XTDE0030", format!("data-type=\"{o}\""))),
        };
        if let Some(c) = opt_avt(&s.case_order, cx)? {
            if !matches!(c.trim(), "upper-first" | "lower-first") {
                return Err(XdmError::new("XTDE0030", format!("case-order=\"{c}\"")));
            }
        }
        specs.push((descending, data_type, s));
    }
    let mut collations = Vec::new();
    let browser = cx.dynx().xsl.browser_profile.get();
    for (_, _, s) in &specs {
        collations.push(match opt_avt(&s.collation, cx)? {
            // a collation not recognised is XSLT's own error, not F&O's
            // FOCH0002 (XSLT 3.0 §13.1.3, XTDE1035; cl plan-0666)
            Some(u) if u.trim() != CODEPOINT => Some(xdm::collation::parse_uri(u.trim()).ok().flatten().ok_or_else(|| XdmError::new("XTDE1035", format!("the collation {u} is not supported")))?),
            Some(_) => None,
            // no collation, lang or case-order: `the collation is chosen in
            // an implementation-defined way' (XSLT 3.0 §13.1.3); the CL
            // engine's choice, the default collation in force (cl plan-0666
            // — until then the codepoint order whatever
            // [xsl:]default-collation said)
            None if s.case_order.is_none() && s.lang.is_none() && s.in_force.is_some() => s.in_force.as_deref().and_then(|u| xdm::collation::parse_uri(u).ok().flatten()),
            None => sort_collation(opt_avt(&s.case_order, cx)?.as_deref(), s.lang.is_some(), browser && !s.default_collation),
        });
    }
    let closures: Vec<Box<dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>> + '_>> = specs
        .iter()
        .zip(&collations)
        .map(|((_, dt, s), c)| {
            // a collation orders strings: a data-type="number" key is
            // converted to a number, never collated (cl plan-0628)
            let c = if matches!(dt, rt::SortDataType::Number) { &None } else { c };
            let f: Box<dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>>> = Box::new(move |f: &Focus<'d>| {
                let inner = cx.with_focus(f.clone());
                let v = match &s.select {
                    Some(e) => crate::funcs::atomize(ev(e, &inner)?)?,
                    None => crate::funcs::atomize(seq_ctor(&s.body, &inner)?)?,
                };
                Ok(match c {
                    Some(c) => v.into_iter().map(|i| match i {
                        Item::Atomic(a @ (AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_))) => Item::Atomic(AtomicValue::string(&collated(&a.string_value(), c))),
                        other => other,
                    }).collect(),
                    None => v,
                })
            });
            f
        })
        .collect();
    let keys: Vec<rt::SortKey<'_, 'd>> = specs.iter().zip(&closures).map(|((desc, dt, s), k)| rt::SortKey { key: k.as_ref(), descending: *desc, data_type: *dt, first_item: s.compat }).collect();
    rt::sort_items(items, &keys)
}

#[allow(clippy::too_many_arguments)]
fn for_each_group<'d>(select: &Expr, by: &GroupBy, composite: bool, collation: &Option<Avt>, sorts: &[Sort], body: &[Instr], cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    let d = cx.dynx();
    let items = ev(select, cx)?;
    let coll = match opt_avt(collation, cx)? {
        // XSLT 3.0's XTDE1110, not F&O's FOCH0002 (cl plan-0666)
        Some(u) if u.trim() != CODEPOINT => Some(xdm::collation::parse_uri(u.trim()).ok().flatten().ok_or_else(|| XdmError::new("XTDE1110", format!("the collation {u} is not supported")))?),
        _ => d.default_collation.borrow().as_deref().filter(|u| *u != CODEPOINT).and_then(|u| xdm::collation::parse_uri(u).ok().flatten()),
    };
    let keyed = |e: &Expr, f: &Focus<'d>| -> XdmResult<Seq<'d>> {
        let v = ev(e, &cx.with_focus(f.clone()))?;
        Ok(match &coll {
            Some(c) => crate::funcs::atomize(v)?.into_iter().map(|i| match i {
                Item::Atomic(a @ (AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_))) => Item::Atomic(AtomicValue::string(&collated(&a.string_value(), c))),
                other => other,
            }).collect(),
            None => v,
        })
    };
    if coll.is_some() && composite {
        xdm::notice::met(xdm::notice::GROUPING_KEY_COLLATED);
    }
    let mut groups = match by {
        GroupBy::By(e) => rt::group_by(items, |f: &Focus<'d>| keyed(e, f), composite)?,
        GroupBy::Adjacent(e) => rt::group_adjacent(items, |f: &Focus<'d>| keyed(e, f), composite)?,
        GroupBy::StartingWith(p) => rt::group_starting_with(items, |i| matches(p, i, d))?,
        GroupBy::EndingWith(p) => rt::group_ending_with(items, |i| matches(p, i, d))?,
    };
    // under a collation the grouping key is the first item's own value
    if coll.is_some() && !composite {
        if let GroupBy::By(e) | GroupBy::Adjacent(e) = by {
            for g in &mut groups {
                if let Some(first) = g.items.first() {
                    let own = crate::funcs::atomize(ev(e, &cx.with_focus(Focus { item: Some(first.clone()), position: 1, size: 1 }))?)?;
                    let collated_key = g.key.first().map(|k| k.string_value()).transpose()?;
                    if let Some(k) = own.into_iter().find(|i| match (i, &coll, &collated_key) {
                        (Item::Atomic(a), Some(c), Some(ck)) => collated(&a.string_value(), c) == *ck,
                        _ => false,
                    }) {
                        g.key = vec![k];
                    }
                }
            }
        }
    }
    let order: Vec<usize> = if sorts.is_empty() {
        (0..groups.len()).collect()
    } else {
        // the groups sorted: each sort key evaluated with the group's first
        // item as the context item and the group as the current group,
        // through the kernel's sort over the groups' indexes
        let index_items: Seq<'d> = (0..groups.len()).map(|i| Item::Atomic(AtomicValue::Integer(xdm::value::Int::Small(i as i64)))).collect();
        let n = groups.len();
        let mut specs = Vec::new();
        for s in sorts {
            let order = avt(&s.order, cx)?;
            let dt = match opt_avt(&s.data_type, cx)?.as_deref().map(str::trim) {
                Some("number") => rt::SortDataType::Number,
                Some("text") => rt::SortDataType::Text,
                _ => rt::SortDataType::ByType,
            };
            specs.push((order.trim() == "descending", dt, s));
        }
        let groups_ref = &groups;
        let closures: Vec<Box<dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>> + '_>> = specs
            .iter()
            .map(|(_, _, s)| {
                let f: Box<dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>>> = Box::new(move |f: &Focus<'d>| {
                    let i = match &f.item {
                        Some(Item::Atomic(AtomicValue::Integer(i))) => i.to_i64().unwrap_or(0) as usize,
                        _ => 0,
                    };
                    let g = &groups_ref[i];
                    let prev = d.xsl.group.replace(Some(Rc::new((g.key.clone(), g.items.clone()))));
                    let inner = cx.with_focus(Focus { item: g.items.first().cloned(), position: i + 1, size: n });
                    let r = match &s.select {
                        Some(e) => ev(e, &inner).and_then(crate::funcs::atomize),
                        None => seq_ctor(&s.body, &inner).and_then(crate::funcs::atomize),
                    };
                    *d.xsl.group.borrow_mut() = prev;
                    r
                });
                f
            })
            .collect();
        let keys: Vec<rt::SortKey<'_, 'd>> = specs.iter().zip(&closures).map(|((desc, dt, _), k)| rt::SortKey { key: k.as_ref(), descending: *desc, data_type: *dt, first_item: false }).collect();
        rt::sort_items(index_items, &keys)?
            .into_iter()
            .map(|i| match i {
                Item::Atomic(AtomicValue::Integer(i)) => i.to_i64().unwrap_or(0) as usize,
                _ => 0,
            })
            .collect()
    };
    let size = groups.len();
    let saved_rule = d.xsl.rule.replace(None);
    let r = (|| {
        for (pos, gi) in order.into_iter().enumerate() {
            let g = &groups[gi];
            let prev = d.xsl.group.replace(Some(Rc::new((g.key.clone(), g.items.clone()))));
            let focus = Focus { item: g.items.first().cloned(), position: pos + 1, size };
            let r = run(body, &cx.with_focus(focus), out);
            *d.xsl.group.borrow_mut() = prev;
            r?;
        }
        Ok(())
    })();
    *d.xsl.rule.borrow_mut() = saved_rule;
    r
}

/// xsl:number's picture split (§12.4): (prefix, (token, separator-after)
/// segments, suffix). A picture with no alphanumeric token is the prefix
/// and the suffix both, and the token `1', as the AOT printer splits it.
fn split_picture(p: &str) -> (String, Vec<(String, Option<String>)>, String) {
    let mut runs: Vec<(bool, String)> = Vec::new();
    for c in p.chars() {
        let alnum = c.is_alphanumeric();
        match runs.last_mut() {
            Some((a, s)) if *a == alnum => s.push(c),
            _ => runs.push((alnum, c.to_string())),
        }
    }
    if !runs.iter().any(|(a, _)| *a) {
        return (p.to_string(), vec![("1".into(), None)], p.to_string());
    }
    let mut prefix = String::new();
    let mut suffix = String::new();
    if runs.first().is_some_and(|(a, _)| !a) {
        prefix = runs.remove(0).1;
    }
    if runs.last().is_some_and(|(a, _)| !a) {
        suffix = runs.pop().expect("a run").1;
    }
    let mut segs: Vec<(String, Option<String>)> = Vec::new();
    for (a, s) in runs {
        if a {
            segs.push((s, None));
        } else if let Some(last) = segs.last_mut() {
            last.1 = Some(s);
        }
    }
    (prefix, segs, suffix)
}

fn number<'d>(n: &Number, cx: &Cx<'_, 'd>) -> XdmResult<String> {
    let d = cx.dynx();
    let opts = rt::number_options(
        opt_avt(&n.grouping_separator, cx)?.as_deref(),
        opt_avt(&n.grouping_size, cx)?.as_deref(),
        opt_avt(&n.ordinal, cx)?.as_deref(),
        opt_avt(&n.lang, cx)?.as_deref(),
        opt_avt(&n.letter_value, cx)?.as_deref(),
        opt_avt(&n.start_at, cx)?.as_deref(),
    )?;
    let markers = match &n.value {
        Some(v) => rt::number_value_markers(&ev(v, cx)?, n.compat)?,
        None => {
            let node = match &n.select {
                Some(e) => {
                    let v = ev(e, cx)?;
                    match v.as_slice() {
                        [Item::Node(x)] => *x,
                        _ => return Err(XdmError::new("XTTE1000", "xsl:number select is not one node")),
                    }
                }
                None => match cx.focus.item.as_ref() {
                    Some(Item::Node(x)) => *x,
                    _ => return Err(XdmError::new("XTTE0990", "xsl:number: the context item is not a node")),
                },
            };
            let count_default = |x: NodeRef<'d>| -> XdmResult<bool> { Ok(rt::same_kind_and_name(x, node)) };
            let count_pat = |x: NodeRef<'d>| -> XdmResult<bool> {
                match &n.count {
                    Some(p) => matches(p, &Item::Node(x), d),
                    None => count_default(x),
                }
            };
            let from_pat = |x: NodeRef<'d>| -> XdmResult<bool> {
                match &n.from {
                    Some(p) => matches(p, &Item::Node(x), d),
                    None => Ok(false),
                }
            };
            let from: Option<rt::NodeTest<'_, 'd>> = if n.from.is_some() { Some(&from_pat) } else { None };
            match n.level.as_str() {
                "multiple" => rt::number_multiple(node, &count_pat, from)?,
                "any" => rt::number_any(node, &count_pat, from)?,
                _ => rt::number_single(node, &count_pat, from)?,
            }
        }
    };
    let markers = rt::number_rebase(markers, &opts.start_at);
    let picture = avt(&n.format, cx)?;
    let (prefix, segs, suffix) = split_picture(&picture);
    let segs: Vec<(&str, Option<&str>)> = segs.iter().map(|(t, s)| (t.as_str(), s.as_deref())).collect();
    Ok(rt::format_numbers(&markers, &prefix, &segs, &suffix, &opts))
}

// ---------------------------------------------------------------------
// keys and documents

/// fn:key (§20.2.2): the nodes of the context node's tree (or TOP's) that
/// the key NAME indexes under one of VALUES.
pub fn key<'d>(name: &str, ns: &[(String, String)], values: Seq<'d>, top: Option<Seq<'d>>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let d = cx.dynx();
    let s = sheet(d)?;
    let wire = {
        let n = name.trim();
        if n.starts_with("Q{") {
            match n.strip_prefix("Q{}") {
                Some(l) => l.to_string(),
                None => n.to_string(),
            }
        } else {
            match n.split_once(':') {
                Some((p, l)) => {
                    let u = ns.iter().rev().find(|(q, _)| q == p).map(|(_, u)| u.clone()).ok_or_else(|| XdmError::new("XTDE1260", format!("the prefix {p} is not bound")))?;
                    format!("Q{{{u}}}{l}")
                }
                None => n.to_string(),
            }
        }
    };
    let defs: Vec<&Key> = s.keys.iter().filter(|k| k.name == wire).collect();
    if defs.is_empty() {
        return Err(XdmError::new("XTDE1260", format!("no xsl:key named {name}")));
    }
    let matchers: Vec<Box<dyn Fn(NodeRef<'d>) -> XdmResult<bool> + '_>> = defs.iter().map(|k| {
        let f: Box<dyn Fn(NodeRef<'d>) -> XdmResult<bool>> = Box::new(move |n: NodeRef<'d>| matches(&k.pattern, &Item::Node(n), d));
        f
    }).collect();
    let users: Vec<Box<dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>> + '_>> = defs.iter().map(|k| {
        let f: Box<dyn Fn(&Focus<'d>) -> XdmResult<Seq<'d>>> = Box::new(move |f: &Focus<'d>| {
            let frame = Frame::new(d);
            let inner = Cx::new(f.clone(), &frame);
            // a content's is the sequence it makes (XSLT 3.0 §20.2.1)
            match &k.value {
                Value::Content(body, _) => seq_ctor(body, &inner),
                v => value(v, &None, &inner),
            }
            .and_then(crate::funcs::atomize)
        });
        f
    }).collect();
    let kd: Vec<rt::KeyDef<'_, 'd>> = matchers.iter().zip(&users).map(|(m, u)| rt::KeyDef { matches: m.as_ref(), use_expr: u.as_ref() }).collect();
    let values = crate::funcs::atomize(values)?;
    rt::key_lookup(name, &cx.focus, &kd, &values, top.as_deref())
}

/// URI without its fragment identifier, which is not followed (cl plan-0727).
fn without_fragment(href: &str, uri: &str) -> String {
    if href.split_once('#').is_some_and(|(_, f)| !f.is_empty()) {
        xdm::notice::met(xdm::notice::FRAGMENT);
    }
    uri.split('#').next().unwrap_or("").to_string()
}

/// The document at HREF, to read as a stream; None where this evaluation has
/// it as a tree, or its host cannot say.
fn open(href: &str, base: &str, cx: &Cx<'_, '_>) -> Option<(Box<dyn std::io::Read>, String)> {
    let d = cx.dynx();
    let uri = if crate::docs::has_scheme(href) { href.to_string() } else { rt::resolve_reference(href, base) };
    let uri = without_fragment(href, &uri);
    if d.xsl.documents.borrow().contains_key(&uri) || d.loaded.borrow().contains_key(&uri) {
        return None;
    }
    let docs = d.docs?;
    Some((docs.open(&docs.path_of(&uri)?)?, uri))
}

/// A document by URI, relative to BASE (or the static base): read once.
pub fn load<'d>(href: &str, base: Option<&str>, cx: &Cx<'_, 'd>) -> XdmResult<&'d xdm::Document> {
    let d = cx.dynx();
    let base = base.map(str::to_string).or_else(|| d.base.borrow().clone());
    let uri = match &base {
        Some(b) if !crate::docs::has_scheme(href) => rt::resolve_reference(href, b),
        _ => href.to_string(),
    };
    let uri = without_fragment(href, &uri);
    if let Some(doc) = d.xsl.documents.borrow().get(&uri) {
        return Ok(doc);
    }
    let doc = d.document(&uri)?.ok_or_else(|| XdmError::new("FODC0002", format!("no document at {uri}")))?;
    d.xsl.documents.borrow_mut().insert(uri, doc);
    Ok(doc)
}

/// fn:document (§20.1): each URI (a node's string value against its base
/// URI, a string against the stylesheet's) read as a document. Under the
/// browser profile (cl plan-0628) a URI whose document cannot be had —
/// missing, refused by the host, not well-formed: an FODC error — gives no
/// node, §20.1's `may recover by ignoring the failure' (libxslt's and the
/// browsers' answer; the engine's FN::*DOCUMENT-FAILURES-IGNORED*); a
/// host's limit (XPDY0130) is never recovered from.
pub fn document_fn<'d>(uris: Seq<'d>, base: Option<Seq<'d>>, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let base_of = match &base {
        Some(b) => match b.first() {
            Some(Item::Node(n)) => Some(rt::fn_base_uri_body(&[Item::Node(*n)])?.first().map(|i| i.string_value()).transpose()?.unwrap_or_default()),
            _ => None,
        },
        None => None,
    };
    let mut out = Vec::new();
    for item in uris {
        let (text, node_base) = match &item {
            Item::Node(n) => (n.string_value(), rt::fn_base_uri_body(&[Item::Node(*n)])?.first().map(|i| i.string_value()).transpose()?),
            Item::Atomic(a) => (a.string_value(), None),
            _ => return Err(XdmError::new("XPTY0004", "fn:document: an item that is not a node or a string")),
        };
        let b = base_of.clone().or(node_base);
        let doc = match load(&text, b.as_deref(), cx) {
            Err(e) if e.code.starts_with("FODC") && cx.dynx().xsl.browser_profile.get() => continue,
            r => r?,
        };
        out.push(Item::Node(doc.root_ref()));
    }
    Ok(crate::eval::doc_order(out))
}

// ---------------------------------------------------------------------
// the plan's view of a sequence constructor

/// A sequence constructor as an expression: an xsl:function's body, a
/// global variable's content.
#[derive(Debug)]
pub struct SeqCtorExpr {
    pub body: Vec<Instr>,
    /// A temporary tree (a variable with content and no `as'), with its base.
    pub tree: Option<Option<String>>,
}

impl Ext for SeqCtorExpr {
    fn eval<'a, 'd>(&self, cx: &Cx<'a, 'd>) -> XdmResult<Seq<'d>> {
        match &self.tree {
            Some(base) => temp_tree(&self.body, base.as_deref(), cx),
            None => {
                // a stylesheet function's body has no captured substrings
                // and no current template rule (§17.2, §6.8)
                let _g = xdm::regex::captures_cleared();
                let d = cx.dynx();
                let saved = d.xsl.rule.replace(None);
                let r = seq_ctor(&self.body, cx);
                *d.xsl.rule.borrow_mut() = saved;
                r
            }
        }
    }
}

/// A value converted to a declared type (a global variable's `as').
#[derive(Debug)]
pub struct Coerced {
    pub e: Expr,
    pub ty: SeqType,
    /// The code a failed conversion raises ([`as_xslt`]; cl plan-0666).
    pub code: &'static str,
}

impl Ext for Coerced {
    fn eval<'a, 'd>(&self, cx: &Cx<'a, 'd>) -> XdmResult<Seq<'d>> {
        let v = self.e.eval(cx)?;
        let what = match self.code {
            "XTTE0780" => "an xsl:function's result",
            "XTTE0590" | "XTDE0700" => "a stylesheet parameter's value",
            _ => "a global variable's value",
        };
        as_xslt(coerce(v, &self.ty, what, cx.dynx()), self.code)
    }
}

/// A global parameter declared required and not supplied (XTDE0050).
#[derive(Debug)]
pub struct Required(pub String);

impl Ext for Required {
    fn eval<'a, 'd>(&self, _cx: &Cx<'a, 'd>) -> XdmResult<Seq<'d>> {
        Err(XdmError::new("XTDE0050", format!("the required parameter ${} is not supplied", self.0)))
    }
}

/// An expression of a module whose static base URI is not the principal
/// module's: evaluated with that base.
#[derive(Debug)]
pub struct WithBase {
    pub base: String,
    pub e: Expr,
}

/// An expression in the scope of an [xsl:]default-collation (§3.7.2).
#[derive(Debug)]
pub struct WithCollation {
    pub collation: String,
    pub e: Expr,
}

impl Ext for WithCollation {
    fn part(&self) -> Option<crate::plan::Part<'_>> {
        Some(crate::plan::Part::Collation(&self.collation, &self.e))
    }

    fn eval<'a, 'd>(&self, cx: &Cx<'a, 'd>) -> XdmResult<Seq<'d>> {
        let d = cx.dynx();
        let prev = d.default_collation.replace(Some(self.collation.clone()));
        let r = self.e.eval(cx);
        *d.default_collation.borrow_mut() = prev;
        r
    }
}

impl Ext for WithBase {
    fn part(&self) -> Option<crate::plan::Part<'_>> {
        Some(crate::plan::Part::Base(&self.base, &self.e))
    }

    fn eval<'a, 'd>(&self, cx: &Cx<'a, 'd>) -> XdmResult<Seq<'d>> {
        let d = cx.dynx();
        let prev = d.base.replace(Some(self.base.clone()));
        let r = self.e.eval(cx);
        *d.base.borrow_mut() = prev;
        r
    }

    fn kind(&self) -> &'static str {
        self.e_kind()
    }
}

impl WithBase {
    fn e_kind(&self) -> &'static str {
        match &self.e {
            Expr::Ext(x) => x.kind(),
            _ => "",
        }
    }
}

// ---------------------------------------------------------------------
// xsl:merge (§15)

/// One merge key value compared with another of the same position: numbers
/// as numbers, everything else as (collated) strings; descending reverses.
fn key_cmp(a: &[AtomicValue], b: &[AtomicValue], desc: &[bool]) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        let num = |v: &AtomicValue| match v {
            AtomicValue::Integer(_) | AtomicValue::Decimal(_) | AtomicValue::Double(_) | AtomicValue::Float(_) | AtomicValue::DerivedInteger(..) => v.string_value().parse::<f64>().ok(),
            _ => None,
        };
        let o = match (num(x), num(y)) {
            (Some(p), Some(q)) => p.partial_cmp(&q).unwrap_or(Ordering::Equal),
            _ => {
                // typed values (dates, times, durations) by their own order
                let lt = rt::value_compare(&[Item::Atomic(x.clone())], &[Item::Atomic(y.clone())], rt::Cmp::Lt);
                let gt = rt::value_compare(&[Item::Atomic(x.clone())], &[Item::Atomic(y.clone())], rt::Cmp::Gt);
                match (lt.as_deref(), gt.as_deref()) {
                    (Ok([Item::Atomic(AtomicValue::Boolean(true))]), _) => Ordering::Less,
                    (_, Ok([Item::Atomic(AtomicValue::Boolean(true))])) => Ordering::Greater,
                    (Ok(_), Ok(_)) => Ordering::Equal,
                    _ => x.string_value().cmp(&y.string_value()),
                }
            }
        };
        let o = if desc.get(i).copied().unwrap_or(false) { o.reverse() } else { o };
        if o != Ordering::Equal {
            return o;
        }
    }
    a.len().cmp(&b.len())
}

fn merge<'d>(m: &Merge, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    let d = cx.dynx();
    // every source's input sequences: (source, items)
    let mut inputs: Vec<(usize, Seq<'d>)> = Vec::new();
    for (si, s) in m.sources.iter().enumerate() {
        let anchors: Vec<Focus<'d>> = if let Some(e) = &s.for_each_item {
            let v = ev(e, cx)?;
            let n = v.len();
            v.into_iter().enumerate().map(|(i, it)| Focus { item: Some(it), position: i + 1, size: n }).collect()
        } else if let Some(e) = &s.for_each_source {
            let mut fs = Vec::new();
            let v = ev(e, cx)?;
            let n = v.len();
            for (i, u) in v.into_iter().enumerate() {
                let doc = load(&u.string_value()?, None, cx)?;
                fs.push(Focus { item: Some(Item::Node(doc.root_ref())), position: i + 1, size: n });
            }
            fs
        } else {
            vec![cx.focus.clone()]
        };
        for f in anchors {
            let items = ev(&s.select, &cx.with_focus(f))?;
            let items = if s.sort_before { sort(items, &s.keys, cx)? } else { items };
            inputs.push((si, items));
        }
    }
    // corresponding merge keys agree in their attributes (XTDE2210)
    let attrs = |k: &Sort| (k.order.as_fixed(), k.data_type.as_ref().and_then(Avt::as_fixed), k.collation.as_ref().and_then(Avt::as_fixed), k.lang.as_ref().and_then(Avt::as_fixed), k.case_order.as_ref().and_then(Avt::as_fixed));
    for s in &m.sources[1..] {
        for (a, b) in s.keys.iter().zip(&m.sources[0].keys) {
            if attrs(a) != attrs(b) {
                return Err(XdmError::new("XTDE2210", "corresponding merge keys differ in lang, order, collation, case-order or data-type"));
            }
        }
    }
    // each item's key, and the order each input must already be in
    let mut desc: Vec<bool> = Vec::new();
    for k in &m.sources[0].keys {
        desc.push(avt(&k.order, cx)?.trim() == "descending");
    }
    let coll: Vec<Option<xdm::collation::Collation>> = m.sources[0].keys.iter().map(|k| match k.collation.as_ref().and_then(Avt::as_fixed) {
        Some(u) if u.trim() != CODEPOINT => xdm::collation::parse_uri(u.trim()).ok().flatten(),
        _ => None,
    }).collect();
    let mut entries: Vec<(Vec<AtomicValue>, usize, usize, Item<'d>, Seq<'d>)> = Vec::new();
    for (ii, (si, items)) in inputs.iter().enumerate() {
        let n = items.len();
        let mut prev: Option<Vec<AtomicValue>> = None;
        for (pos, it) in items.iter().enumerate() {
            let inner = cx.with_focus(Focus { item: Some(it.clone()), position: pos + 1, size: n });
            let mut key = Vec::new();
            let mut raw = Vec::new();
            for (k, spec) in m.sources[*si].keys.iter().enumerate() {
                let v = match &spec.select {
                    Some(e) => crate::funcs::atomize(ev(e, &inner)?)?,
                    None => crate::funcs::atomize(seq_ctor(&spec.body, &inner)?)?,
                };
                let a = match v.as_slice() {
                    [Item::Atomic(a)] => a.clone(),
                    [] => return Err(XdmError::new("XTTE1020", "a merge key is empty")),
                    _ => return Err(XdmError::new("XTTE1020", "a merge key of several items")),
                };
                raw.push(Item::Atomic(a.clone()));
                let a = match (&coll.get(k).cloned().flatten(), &a) {
                    (Some(c), AtomicValue::String(..) | AtomicValue::UntypedAtomic(_)) => AtomicValue::string(&collated(&a.string_value(), c)),
                    (_, AtomicValue::UntypedAtomic(s)) => AtomicValue::string(s),
                    _ => a,
                };
                key.push(a);
            }
            if let Some(p) = &prev {
                if key_cmp(p, &key, &desc) == std::cmp::Ordering::Greater {
                    return Err(XdmError::new("XTDE2220", "a merge input is not in merge key order"));
                }
            }
            prev = Some(key.clone());
            entries.push((key, ii, pos, it.clone(), raw));
        }
    }
    // every key comparable with every other (XTTE2230)
    for w in entries.windows(2) {
        for (x, y) in w[0].0.iter().zip(&w[1].0) {
            let num = |v: &AtomicValue| matches!(v, AtomicValue::Integer(_) | AtomicValue::Decimal(_) | AtomicValue::Double(_) | AtomicValue::Float(_) | AtomicValue::DerivedInteger(..));
            let stringy = |v: &AtomicValue| matches!(v, AtomicValue::String(..) | AtomicValue::UntypedAtomic(_) | AtomicValue::AnyUri(_));
            let ok = (num(x) && num(y)) || (stringy(x) && stringy(y)) || rt::value_compare(&[Item::Atomic(x.clone())], &[Item::Atomic(y.clone())], rt::Cmp::Lt).is_ok();
            if !ok {
                return Err(XdmError::new("XTTE2230", "merge key values that cannot be compared"));
            }
        }
    }
    // the merge: stable by key, then input, then position
    entries.sort_by(|a, b| key_cmp(&a.0, &b.0, &desc).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..entries.len() {
        match groups.last_mut() {
            Some(g) if key_cmp(&entries[g[0]].0, &entries[i].0, &desc) == std::cmp::Ordering::Equal => g.push(i),
            _ => groups.push(vec![i]),
        }
    }
    let names: Vec<Option<String>> = m.sources.iter().map(|s| s.name.clone()).collect();
    let size = groups.len();
    let saved = d.xsl.merge.borrow().clone();
    let r = (|| {
        for (gi, g) in groups.iter().enumerate() {
            let mut members: Vec<(Option<String>, Item<'d>)> = g.iter().map(|&i| (names[inputs[entries[i].1].0].clone(), entries[i].3.clone())).collect();
            // in source order, then input order
            let mut order: Vec<(usize, usize, usize)> = g.iter().enumerate().map(|(k, &i)| (inputs[entries[i].1].0, entries[i].1 * 1_000_000 + entries[i].2, k)).collect();
            order.sort();
            members = order.iter().map(|(_, _, k)| members[*k].clone()).collect();
            let key = entries[g[0]].4.clone();
            *d.xsl.merge.borrow_mut() = Some(Rc::new((members.clone(), key, names.clone())));
            let focus = Focus { item: members.first().map(|(_, i)| i.clone()), position: gi + 1, size };
            run(&m.action, &cx.with_focus(focus), out)?;
        }
        Ok(())
    })();
    *d.xsl.merge.borrow_mut() = saved;
    r
}

// ---------------------------------------------------------------------
// accumulators (§18.2)

/// accumulator-before / accumulator-after NAME at the context node: the
/// kernel's walk of the context node's tree, the rules' patterns and
/// values evaluated here.
pub fn accumulator<'d>(name: &str, after: bool, cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let d = cx.dynx();
    let s = sheet(d)?;
    let (id, acc) = s.accumulators.iter().enumerate().find(|(_, a)| a.name == name).ok_or_else(|| XdmError::new("XTDE3340", format!("no accumulator named {name}")))?;
    let initial = |f: &Focus<'d>| -> XdmResult<Seq<'d>> {
        let frame = Frame::new(d);
        let v = acc.initial.eval(&Cx::new(f.clone(), &frame))?;
        match &acc.ty {
            Some(t) => coerce(v, t, "an accumulator's initial value", d),
            None => Ok(v),
        }
    };
    let matchers: Vec<Box<dyn Fn(NodeRef<'d>) -> XdmResult<bool> + '_>> = acc.rules.iter().map(|r| {
        let f: Box<dyn Fn(NodeRef<'d>) -> XdmResult<bool>> = Box::new(move |n: NodeRef<'d>| matches(&r.pattern, &Item::Node(n), d));
        f
    }).collect();
    let values: Vec<Box<dyn Fn(&Focus<'d>, Seq<'d>) -> XdmResult<Seq<'d>> + '_>> = acc.rules.iter().map(|r| {
        let f: Box<dyn Fn(&Focus<'d>, Seq<'d>) -> XdmResult<Seq<'d>>> = Box::new(move |f: &Focus<'d>, v: Seq<'d>| {
            let frame = Frame::new(d);
            frame.locals.borrow_mut().push(v);
            let nv = value_as(&r.value, &acc.ty.clone().or(Some(SeqType::any())), &Cx::new(f.clone(), &frame), None)?;
            Ok(nv)
        });
        f
    }).collect();
    let rules: Vec<rt::AccRule<'_, 'd>> = acc.rules.iter().zip(matchers.iter().zip(&values)).map(|(r, (m, v))| rt::AccRule { phase: if r.end { rt::AccPhase::End } else { rt::AccPhase::Start }, matches: m.as_ref(), value: v.as_ref() }).collect();
    let def = rt::AccDef { initial: &initial, rules: &rules };
    rt::accumulator_value(&d.xsl.accumulators, id, &def, &cx.focus, if after { rt::AccPhase::End } else { rt::AccPhase::Start }, &[], if after { "fn:accumulator-after" } else { "fn:accumulator-before" })
}
