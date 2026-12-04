//! Running a compiled stylesheet (XSLT 3.0 §2.3): the dynamic context
//! set up — the stylesheet's functions, global variables (evaluated when
//! first read, as the plan's XQuery globals are), decimal formats, static
//! base — the source stripped of whitespace as xsl:strip-space says, then
//! the initial template or the initial mode applied, into a result tree.

use super::exec::{self, seq_ctor, R};
use super::ir::*;
use crate::ctx::{coerce, Cx, Dyn, Frame};
use crate::plan::{Compiler, Scope, StaticContext};
use std::rc::Rc;
use std::sync::Arc;
use xdm::builder::Builder;
use xdm::rt::{self, Focus, Item, Seq};
use xdm::{Document, XdmError, XdmResult};

/// How a transformation is invoked (§2.3).
#[derive(Default)]
pub struct Invocation<'d> {
    /// The global context item, and the default initial match selection.
    pub source: Option<Item<'d>>,
    /// The source's document is another evaluation's, which knows its URI
    /// (fn:transform's source-node), and not one read for this run.
    pub nested: bool,
    /// An initial match selection other than the source.
    pub selection: Option<Seq<'d>>,
    /// The initial template, by the plan's name (`local', `Q{uri}local').
    pub template: Option<String>,
    /// The initial mode, by name ("#unnamed" or `Q{uri}local'), None the
    /// default mode.
    pub mode: Option<String>,
    /// The initial function: its name, its arguments.
    pub function: Option<(String, Vec<Seq<'d>>)>,
    pub params: Vec<(String, Seq<'d>)>,
    pub template_params: Vec<(String, Seq<'d>)>,
    pub tunnel_params: Vec<(String, Seq<'d>)>,
    /// Deliver the raw result (a sequence) rather than build a tree.
    pub raw: bool,
    /// The source, to be read as a stream by the initial mode in place of
    /// SOURCE (cl plan-0699): where [`streams_source`] says it can be.
    pub stream: Option<Stream>,
}

/// An event sink that takes nothing: what an [`Observer`] with neither text
/// nor events gives to.
struct Ignored;

impl xdm::events::EventSink for Ignored {}

/// A document's bytes as they come, and its URI.
pub struct Stream {
    pub input: Box<dyn std::io::Read>,
    pub uri: String,
}

/// Can the source be read as a stream by SHEET's initial mode (MODE, or its
/// default)? Where not, why: the caller reads a tree of it.
pub fn streams_source(sheet: &Stylesheet, d: &Dyn<'_>, mode: Option<&str>) -> Result<(), &'static str> {
    let m = match mode {
        Some(m) => sheet.mode_index(m).ok_or("no such mode")?,
        None => sheet.default_mode,
    };
    if !sheet.modes[m].streamable {
        return Err("the initial mode is not declared streamable");
    }
    // a streamed source is no global context item
    if sheet.globals.iter().any(|g| g.expr.uses_focus()) {
        return Err("a global variable reads the source");
    }
    super::streamed::refuses(sheet, d).map_or(Ok(()), Err)
}

/// What a transformation produced: its principal result, as a tree or a
/// raw sequence, the serialization parameters in force for it, and the
/// secondary results (href, tree, parameters).
pub struct Outcome<'d> {
    pub tree: Option<Rc<Document>>,
    pub raw: Seq<'d>,
    pub params: crate::serfn::Params,
    pub secondary: Vec<(String, Rc<Document>, crate::serfn::Params)>,
    /// Did an xsl:result-document write the principal result?
    pub principal_written: bool,
    /// PARAMS' method is §26's default for the result tree because no
    /// xsl:output named one (cl plan-0628): the host's answer, as the
    /// engine's TRANSFORM-TO-STRING gives it. A caller holding the result
    /// to the CL engine's oracle serializes by the declared method instead,
    /// as tools/xslt-engine-answers.lisp does (examples/xslt.rs).
    pub output_method_by_default: bool,
    /// What this run met that the processor is known to get wrong, one a
    /// cause (cl plan-0727). [`Stylesheet::noticed`] has the compiler's too,
    /// and the serialization's.
    pub notices: Vec<super::notice::Notice>,
}

/// The stylesheet's state installed in D: its functions, globals (the
/// invocation's parameters supplied), decimal formats, base URI.
pub fn install<'d>(sheet: &Arc<Stylesheet>, d: &Dyn<'d>, inv: &Invocation<'d>) -> XdmResult<()> {
    *d.xsl.sheet.borrow_mut() = Some(Arc::clone(sheet));
    *d.user.borrow_mut() = Arc::clone(&sheet.functions);
    *d.base.borrow_mut() = Some(sheet.base.clone());
    *d.decimal_formats.borrow_mut() = sheet.decimal_formats.clone();
    *d.namespaces.borrow_mut() = sheet.namespaces.iter().filter(|(p, _)| !p.is_empty() && p != "xml").cloned().collect();
    *d.context_item.borrow_mut() = inv.source.clone();
    // the source is the document at its URI: fn:document-uri's answer (F&O
    // 3.1 §2.6), and what fn:doc and fn:document give for it
    if let Some(Item::Node(n)) = inv.source.as_ref().filter(|_| !inv.nested) {
        if let (xdm::NodeKind::Document, Some(u)) = (n.kind(), &n.document().base_uri) {
            d.loaded.borrow_mut().entry(u.clone()).or_insert_with(|| n.document());
        }
    }
    let mut pending = d.pending.borrow_mut();
    for g in &sheet.globals {
        if g.param {
            if let Some((_, v)) = inv.params.iter().find(|(n, _)| *n == g.name) {
                let v = match &g.ty {
                    Some(t) => super::exec::as_xslt(coerce(v.clone(), t, "a stylesheet parameter", d), "XTTE0590")?,
                    None => v.clone(),
                };
                d.globals.borrow_mut().insert(g.name.clone(), v);
                continue;
            }
        }
        pending.insert(g.name.clone(), Arc::new((g.expr.clone(), None)));
    }
    rt::generate_id_reset();
    rt::synthesised_ns_reset();
    Ok(())
}

/// The source document as xsl:strip-space and xsl:preserve-space leave it.
pub fn strip<'d>(sheet: &Stylesheet, doc: &'d Document, d: &Dyn<'d>) -> &'d Document {
    if sheet.strip.iter().all(|r| !r.strip) {
        return doc;
    }
    match d.arena {
        Some(a) => rt::strip_space(doc, &sheet.strip, a),
        None => doc,
    }
}

pub use xdm::builder::default_method;

/// SHEET run in D as INV says.
pub fn run<'d>(sheet: &Arc<Stylesheet>, d: &Dyn<'d>, inv: Invocation<'d>) -> XdmResult<Outcome<'d>> {
    run_to(sheet, d, inv, None)
}

/// [`run`], the principal result given to SINK as its text, in parts as it is
/// made where streamed evaluation makes it so and its serialization can be
/// (cl plan-0699, [`crate::serfn::InParts`]); the [`Outcome`] has no tree. An
/// error after some of it was given leaves that with the host. CHOOSES: where
/// no xsl:output names a method the result's first element does (XSLT 3.0
/// §26), as a host that serializes [`Outcome::params`] has it; else the
/// declared default, xml.
pub fn run_in_parts<'d>(sheet: &Arc<Stylesheet>, d: &Dyn<'d>, inv: Invocation<'d>, chooses: bool, sink: impl FnMut(&str) -> XdmResult<()> + 'static) -> XdmResult<Outcome<'d>> {
    run_to(sheet, d, inv, Some(Observer { text: Some((chooses, Box::new(sink))), ..Observer::default() }))
}

/// The principal result written by an xsl:result-document inside another and
/// beside it too.
fn twice() -> XdmError {
    XdmError::new("XTDE1490", "an xsl:result-document within another writes to the principal result, which has been written to: two results at one URI")
}

/// What a consumer of a run is given as it goes (cl plan-0730): the
/// principal result's text in parts ([`run_in_parts`]'s), its STRUCTURE as
/// events ([`xdm::events::EventSink`]), a [`xdm::events::Complete`] per
/// result document, and, where asked for, [`xdm::events::Progress`]. Nothing
/// given is ever taken back: what a construct may still withdraw
/// (xsl:try's body, xsl:where-populated, xsl:on-empty) reaches neither the
/// text nor the events until it is decided. An error after some of it was
/// given leaves that with the host, and the run's error is the only word
/// that it ended there.
#[derive(Default)]
pub struct Observer {
    /// The principal result's text, as [`run_in_parts`] gives it: whether the
    /// result chooses its method, and what takes the text.
    pub text: Option<(bool, Box<dyn FnMut(&str) -> XdmResult<()>>)>,
    /// The events: the principal result's as it is made (where the text is
    /// held to the end — indent, a DOCTYPE, a method not yet chosen — they
    /// are too; with no text asked for, never), each result document's
    /// completion, and progress.
    pub events: Option<Box<dyn xdm::events::EventSink>>,
    /// A progress event every so many bytes read of the streamed source
    /// ([`Invocation::stream`]); None, the default, none, and nothing
    /// counted.
    pub progress_every: Option<u64>,
}

/// [`run`], what it makes given to OBS as it is made ([`Observer`]). With
/// events and no text the principal result is not serialized; with a raw
/// result its items are given at the end, each node as its events and each
/// other item as [`xdm::events::EventSink::item`].
pub fn run_observed<'d>(sheet: &Arc<Stylesheet>, d: &Dyn<'d>, inv: Invocation<'d>, obs: Observer) -> XdmResult<Outcome<'d>> {
    run_to(sheet, d, inv, Some(obs))
}

/// A source's bytes, counted as they are read (progress, cl plan-0730).
struct Counted(Box<dyn std::io::Read>, Rc<std::cell::Cell<u64>>);

impl std::io::Read for Counted {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(out)?;
        self.1.set(self.1.get() + n as u64);
        Ok(n)
    }
}

/// A run, and what it met that this processor is known to get wrong (cl
/// plan-0727): the thread's word is the run's own between these two lines,
/// and an outer run's (fn:transform) is put back.
fn run_to<'d>(sheet: &Arc<Stylesheet>, d: &Dyn<'d>, inv: Invocation<'d>, obs: Option<Observer>) -> XdmResult<Outcome<'d>> {
    let outer = xdm::notice::begin();
    let ran = run_within(sheet, d, inv, obs);
    let met = xdm::notice::end(outer);
    ran.map(|mut out| {
        out.notices = super::notice::of_bits(met, &sheet.sites, &sheet.base);
        out.notices.append(&mut d.xsl.noticed.borrow_mut());
        out
    })
}

fn run_within<'d>(sheet: &Arc<Stylesheet>, d: &Dyn<'d>, mut inv: Invocation<'d>, obs: Option<Observer>) -> XdmResult<Outcome<'d>> {
    install(sheet, d, &inv)?;
    let mut obs = obs;
    // the source's bytes counted only where progress is asked for: nothing
    // made otherwise (cl plan-0730 S3, the speedo's allocations)
    let read = matches!(&obs, Some(Observer { progress_every: Some(_), events: Some(_), .. })).then(|| Rc::new(std::cell::Cell::new(0u64)));
    if let Some(r) = &read {
        if let Some(st) = inv.stream.take() {
            inv.stream = Some(Stream { input: Box::new(Counted(st.input, Rc::clone(r))), uri: st.uri });
        }
    }
    // raw: the items are given when they are made, at the end
    let raw_events = if inv.raw { obs.as_mut().and_then(|o| o.events.take()) } else { None };
    if inv.raw {
        obs = None;
    }
    let stream = std::cell::RefCell::new(inv.stream.take());
    let frame = Frame::new(d);
    let focus = match &inv.source {
        Some(i) => Focus { item: Some(i.clone()), position: 1, size: 1 },
        None => Focus::absent(),
    };
    let cx = Cx::new(focus, &frame);
    let tunnel = Rc::new(inv.tunnel_params.clone());
    let initial = |out: &mut Builder| -> R {
        if let Some((name, args)) = &inv.function {
            let f = sheet.functions.iter().position(|u| crate::xslt::compile::wire(&u.uri, &u.local) == *name && u.f.params.len() == args.len()).ok_or_else(|| XdmError::new("XTDE0041", format!("no function {name}#{}", args.len())))?;
            let uf = &sheet.functions[f];
            let mut vals = Vec::new();
            for (a, (_, t)) in args.iter().zip(&uf.f.params) {
                vals.push(match t {
                    Some(t) => coerce(a.clone(), t, "an initial function's argument", d)?,
                    None => a.clone(),
                });
            }
            let v = crate::xqeval::call_body(&uf.f, vals, &cx)?;
            exec::push_items(out, &v);
            return Ok(());
        }
        // XSLT 3.0 §2.3.4: invoked with nothing to process — no source, no
        // selection, no mode and no template — the entry is call-template
        // of xsl:initial-template where the stylesheet declares it, else
        // XTDE0040 (cl plan-0601 R3; the engine's
        // %IMPLICIT-INITIAL-TEMPLATE and CHECK-SOMETHING-TO-PROCESS)
        let implicit = format!("Q{{{}}}initial-template", super::XSL_NS);
        let stream = stream.borrow_mut().take();
        let template = match (&inv.template, &inv.source, &inv.selection, &inv.mode) {
            (Some(t), ..) => Some(t),
            _ if stream.is_some() => None,
            (None, None, None, None) if sheet.named.contains_key(&implicit) => Some(&implicit),
            (None, None, None, None) => return Err(XdmError::new("XTDE0040", "nothing to process: no source, no initial match selection or mode, and no xsl:initial-template")),
            _ => None,
        };
        if let Some(t) = template {
            let idx = *sheet.named.get(t).ok_or_else(|| XdmError::new("XTDE0040", format!("no template named {t}")))?;
            exec::context_required(idx, &cx.focus, &cx)?;
            return exec::invoke(idx, cx.focus.clone(), &inv.template_params, Rc::clone(&tunnel), &cx, out);
        }
        let mode = match &inv.mode {
            Some(m) => sheet.mode_index(m).ok_or_else(|| XdmError::new("XTDE0045", format!("no mode {m}")))?,
            None => sheet.default_mode,
        };
        if let Some(Stream { input, uri }) = stream {
            return super::streamed::principal(mode, input, &uri, &inv.template_params, Rc::clone(&tunnel), &cx, out);
        }
        let selection = match (&inv.selection, &inv.source) {
            (Some(s), _) => s.clone(),
            (None, Some(i)) => vec![i.clone()],
            (None, None) => return Err(XdmError::new("XTDE0044", "no initial match selection and no initial template")),
        };
        exec::apply(mode, selection, &inv.template_params, Rc::clone(&tunnel), &cx, out)
    };
    // a limit's refusal an xsl:try caught is the run's (cl plan-0725)
    let body = |out: &mut Builder| initial(out).and_then(|_| d.meter.refused());
    let (tree, raw) = if inv.raw {
        let mut b = Builder::new();
        b.set_sequence_mode(true);
        body(&mut b)?;
        let arena = d.arena.ok_or_else(|| XdmError::new("XDMK0001", "no arena"))?;
        let items = b.finish_items(arena, None)?;
        if let Some(sink) = raw_events {
            let mut e = xdm::events::Events::new(sink);
            for it in &items {
                match it {
                    Item::Node(n) if n.kind() == xdm::tree::NodeKind::Document => {
                        e.begin();
                        xdm::events::Drain::whole(&mut e, *n);
                        e.finish();
                        e.next_document();
                    }
                    Item::Node(n) => xdm::events::Drain::whole(&mut e, *n),
                    other => e.item(&other.string_value().unwrap_or_default()),
                }
            }
        }
        (None, items)
    } else if let Some(obs) = obs {
        let mut made = match (obs.text, obs.events) {
            (Some((chooses, sink)), events) => {
                let p = crate::serfn::InParts::new(sheet.output.clone(), chooses && !sheet.method_declared, sink);
                match events {
                    Some(e) => p.with_events(e),
                    None => p,
                }
            }
            (None, events) => crate::serfn::InParts::events_only(sheet.output.clone(), !sheet.method_declared, events.unwrap_or_else(|| Box::new(Ignored))),
        };
        if let (Some(every), Some(r)) = (obs.progress_every, &read) {
            made = made.with_progress(every, Rc::clone(r));
        }
        let parts = Rc::new(std::cell::RefCell::new(Some(made)));
        // each secondary result's completion, to the same events
        let told = Rc::clone(&parts);
        let completed: super::Completed = Rc::new(std::cell::RefCell::new(move |c: &xdm::events::Complete, _: &Rc<Document>| {
            if let Some(e) = told.borrow_mut().as_mut().and_then(|p| p.events()) {
                e.sink().complete(c);
            }
        }));
        let host_told = d.xsl.completed.borrow_mut().replace(Rc::clone(&completed));
        if let Some(h) = host_told.clone() {
            // the host's own hook is told too, after the events
            *d.xsl.completed.borrow_mut() = Some(Rc::new(std::cell::RefCell::new(move |c: &xdm::events::Complete, t: &Rc<Document>| {
                (completed.borrow_mut())(c, t);
                (h.borrow_mut())(c, t);
            })));
        }
        // an xsl:result-document's output definition, where one writes the
        // principal result
        fn output(d: &Dyn<'_>, p: &mut crate::serfn::InParts<'static>) {
            if let Some(o) = &*d.xsl.output.borrow() {
                p.set_params(o.clone(), d.xsl.method_by_default.get());
            }
        }
        let mut b = Builder::new();
        b.set_item_separator(sheet.output.item_separator.as_deref());
        let takes = Rc::clone(&parts);
        let take: super::TakesPart = Rc::new(move |d, b| match &mut *takes.borrow_mut() {
            Some(p) => {
                output(d, p);
                p.part(b)
            }
            None => Ok(()),
        });
        *d.xsl.parts.borrow_mut() = Some((&b as *const Builder as usize, take));
        let r = body(&mut b);
        *d.xsl.parts.borrow_mut() = None;
        *d.xsl.completed.borrow_mut() = host_told;
        r?;
        b.check()?;
        let mut p = parts.borrow_mut().take().expect("there until the end");
        output(d, &mut p);
        if let Some(extra) = d.xsl.deferred.borrow_mut().take() {
            if p.begun() || !b.is_empty() {
                return Err(twice());
            }
            b = extra;
        }
        // what wrote secondary results alone wrote no principal one
        let empty = !p.begun() && b.is_empty() && !d.xsl.secondary.borrow().is_empty() && !d.xsl.hrefs.borrow().iter().any(|h| h.is_empty());
        if !empty {
            p.finish(b)?;
        }
        (None, Vec::new())
    } else {
        let mut b = Builder::new();
        b.set_item_separator(sheet.output.item_separator.as_deref());
        body(&mut b)?;
        b.check()?;
        let mut doc = b.finish();
        if let Some(extra) = d.xsl.deferred.borrow_mut().take() {
            if doc.root_ref().children().next().is_some() {
                return Err(twice());
            }
            extra.check()?;
            doc = extra.finish();
        }
        (Some(doc), Vec::new())
    };
    let principal_written = d.xsl.hrefs.borrow().iter().any(|h| h.is_empty());
    let by_result_document = d.xsl.output.borrow().is_some();
    let mut params = d.xsl.output.borrow_mut().take().unwrap_or_else(|| sheet.output.clone());
    // §26's default method chooses from the result tree whenever no output
    // definition named one: an xsl:result-document's (method_by_default),
    // or the unnamed xsl:output's, or none at all (cl plan-0628: an html
    // root with no xsl:output was written by the xml method)
    let output_method_by_default = !by_result_document && !sheet.method_declared;
    if d.xsl.method_by_default.get() || output_method_by_default {
        if let Some(t) = &tree {
            params.method = default_method(t).to_string();
        }
    }
    let mut secondary = std::mem::take(&mut *d.xsl.secondary.borrow_mut());
    // the browser profile's html URI attributes (cl plan-0628), in every
    // result the transformation serializes
    if d.xsl.browser_profile.get() {
        params.libxslt_uri_attributes = true;
        for (_, _, p) in &mut secondary {
            p.libxslt_uri_attributes = true;
        }
    }
    Ok(Outcome { tree, raw, params, secondary, principal_written, output_method_by_default, notices: Vec::new() })
}

/// xsl:evaluate (§10.4): the expression's text compiled now, in the static
/// context of the instruction's namespaces with the with-params as its
/// variables, and evaluated with the context item asked for.
pub fn evaluate<'d>(e: &Evaluate, cx: &Cx<'_, 'd>, out: &mut Builder) -> R {
    let d = cx.dynx();
    let text = rt::simple_content(&exec::ev(&e.xpath, cx)?, " ")?;
    let names: Vec<String> = e.with_params.iter().map(|p| p.name.clone()).collect();
    let st = crate::parse::write::Statics { namespaces: e.namespaces.iter().filter(|(p, _)| !p.is_empty()).cloned().collect(), default_element_namespace: String::new() };
    let ir = crate::parse::on_stack(crate::parse::STACK, || super::compile::read_xpath(&text, &st).map_err(|x| (x.code, x.message))).expect("no panic")
        .map_err(|(code, message)| if code == "XPST0003" { XdmError::new("XTDE3160", message) } else { XdmError::new(&code, message) })?;
    let mut sc = StaticContext { xslt: true, ..StaticContext::default() };
    sc.namespaces.extend(e.namespaces.iter().filter(|(p, _)| !p.is_empty()).cloned());
    sc.globals = names.clone();
    let c = Compiler::new(&sc);
    *c.scopes.borrow_mut() = vec![Scope::default()];
    let plan = c.expr(&ir).map_err(|x| match x {
        crate::plan::CompileError::Static(x) => XdmError::new("XTDE3160", format!("{} {}", x.code, x.message)),
        crate::plan::CompileError::NotYet { bucket, key } => crate::plan::not_yet_error(bucket, key),
    })?;
    let mut vals = Vec::new();
    for p in &e.with_params {
        // a with-param's conversion failing is xsl:evaluate's XTTE0590 (the
        // CL engine's; the W3C case evaluate-018d accepts it; cl plan-0666)
        vals.push((p.name.clone(), exec::value_as(&p.value, &p.ty, cx, Some("XTTE0590"))?));
    }
    let focus = match &e.context_item {
        Some(ci) => {
            let v = exec::ev(ci, cx)?;
            match v.len() {
                0 => Focus::absent(),
                1 => Focus { item: v.into_iter().next(), position: 1, size: 1 },
                _ => return Err(XdmError::new("XTTE3210", "xsl:evaluate's context item is more than one item")),
            }
        }
        None => Focus::absent(),
    };
    let saved: Vec<(String, Option<Seq<'d>>)> = vals.iter().map(|(n, _)| (n.clone(), d.globals.borrow().get(n).cloned())).collect();
    for (n, v) in vals {
        d.globals.borrow_mut().insert(n, v);
    }
    let frame = Frame::new(d);
    let r = plan.eval(&Cx::new(focus, &frame));
    for (n, v) in saved {
        match v {
            Some(v) => {
                d.globals.borrow_mut().insert(n, v);
            }
            None => {
                d.globals.borrow_mut().remove(&n);
            }
        }
    }
    // the plan compiled here is dropped: its addresses may be another's
    // next, so no join index built over them is kept (cl plan-0645)
    d.joins.borrow_mut().clear();
    let v = r?;
    let v = match &e.as_type {
        Some(t) => coerce(v, t, "xsl:evaluate's result", d)?,
        None => v,
    };
    exec::push_items(out, &v);
    let _ = seq_ctor;
    Ok(())
}

/// No other modules or documents: a stylesheet that asks for one does not
/// find it.
struct Nothing;

impl super::compile::Resources for Nothing {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

static NOTHING: Nothing = Nothing;

/// STYLESHEET's text run over SOURCE's (or none, with the initial
/// TEMPLATE), its principal result serialized: the pins' entry
/// (tests/xslt_forms.rs). An error is its code.
pub fn transform_text(stylesheet: &str, source: Option<&str>, template: Option<&str>) -> Result<String, String> {
    let sheet = super::compile::compile_text(stylesheet, "file:///pins/stylesheet.xsl", &NOTHING).map_err(|e| e.code)?;
    let arena = xdm::arena::TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let source = match source {
        Some(s) => {
            let doc: &Document = arena.alloc(Document::parse(s).map_err(|e| e.code)?);
            Some(Item::Node(strip(&sheet, doc, &d).root_ref()))
        }
        None => None,
    };
    let inv = Invocation { source, template: template.map(str::to_string), ..Invocation::default() };
    let out = run(&sheet, &d, inv).map_err(|e| e.code)?;
    let doc = out.tree.expect("a tree");
    crate::serfn::serialize_document_checked(&doc, &out.params).map_err(|e| e.code)
}

// ---------------------------------------------------------------------
// fn:transform (F&O 3.1 §16.3.2, plan-0039 S4)

/// The runtime compiler as fn:transform's processor.
pub struct Runtime;

pub static RUNTIME: Runtime = Runtime;

impl crate::ctx::Transformer for Runtime {
    fn transform<'d>(&self, options: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
        fn_transform(options, cx)
    }
}

/// The modules a compilation asks for, fetched by the caller's thread from
/// its document source between attempts (the compiler runs on the parser's
/// thread, which the caller's document source cannot cross to).
struct Fetched {
    /// What is left of the caller's limits; not its stack's, another thread's.
    quota: crate::ctx::Quota,
    have: std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>,
    missed: std::sync::Mutex<Vec<String>>,
}

impl super::compile::Resources for Fetched {
    fn quota(&self) -> crate::ctx::Quota {
        self.quota
    }
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        if let Some(b) = self.have.lock().expect("the fetched modules").get(uri) {
            return Some(b.clone());
        }
        self.missed.lock().expect("the missed modules").push(uri.to_string());
        None
    }
}

fn foxt0002(what: impl Into<String>) -> XdmError {
    XdmError::new("FOXT0002", format!("fn:transform: {}", what.into()))
}

/// The bytes at URI through D's document source.
fn fetch(d: &Dyn<'_>, uri: &str) -> Option<Vec<u8>> {
    let docs = d.docs?;
    let path = docs.path_of(uri)?;
    docs.bytes(&path).map(<[u8]>::to_vec)
}

/// TEXT compiled at BASE, its modules fetched through D.
fn compile_fetching(text: &str, base: &str, d: &Dyn<'_>, statics: &[(String, Vec<xdm::AtomicValue>)]) -> XdmResult<Arc<Stylesheet>> {
    let f = Fetched { quota: crate::ctx::Quota { stack: None, ..d.meter.left() }, have: Default::default(), missed: Default::default() };
    loop {
        let r = super::compile::compile_text_with(text, base, &f, statics);
        let missed = std::mem::take(&mut *f.missed.lock().expect("the missed modules"));
        if r.is_ok() || missed.is_empty() {
            return r;
        }
        let mut found = false;
        for uri in missed {
            if let Some(b) = fetch(d, &uri) {
                f.have.lock().expect("the fetched modules").insert(uri, b);
                found = true;
            }
        }
        if !found {
            return r;
        }
    }
}

fn string_option(v: &Seq<'_>) -> Option<String> {
    match v.as_slice() {
        [Item::Atomic(a @ (xdm::AtomicValue::String(..) | xdm::AtomicValue::UntypedAtomic(_) | xdm::AtomicValue::AnyUri(_)))] => Some(a.string_value()),
        _ => None,
    }
}

fn qname_wire(a: &xdm::AtomicValue) -> Option<String> {
    match a {
        xdm::AtomicValue::QName(q) => Some(super::compile::wire(q.namespace.as_deref().unwrap_or(""), &q.local)),
        _ => None,
    }
}

/// A map(xs:QName, item()*) option as (name, value) pairs; FOXT0002 for a
/// key that is not an xs:QName (F&O 3.1 §16.3.2: `an error is detected in the
/// supplied parameters').
fn params_of<'d>(v: Option<Seq<'d>>) -> XdmResult<Vec<(String, Seq<'d>)>> {
    match v.as_deref() {
        None => Ok(Vec::new()),
        Some([Item::Map(m)]) => m.entries.iter().map(|(k, v)| qname_wire(k).map(|n| (n, v.clone())).ok_or_else(|| foxt0002("a parameter name is not an xs:QName"))).collect(),
        Some(_) => Err(XdmError::new("XPTY0004", "fn:transform: a parameters option is not a map")),
    }
}

/// fn:transform($options).
pub fn fn_transform<'d>(options: &[Item<'d>], cx: &Cx<'_, 'd>) -> XdmResult<Seq<'d>> {
    let d = cx.dynx();
    let m = match options {
        [Item::Map(m)] => Rc::clone(m),
        _ => return Err(XdmError::new("XPTY0004", "fn:transform: $options is not a map")),
    };
    let get = |k: &str| m.get(&xdm::AtomicValue::string(k)).cloned();
    let has = |k: &str| get(k).is_some();
    // the option table's types (the option parameter conventions)
    for k in ["stylesheet-params", "static-params", "template-params", "tunnel-params", "vendor-options", "serialization-params", "requested-properties"] {
        if let Some(v) = get(k) {
            if !matches!(v.as_slice(), [Item::Map(_)]) {
                return Err(XdmError::new("XPTY0004", format!("fn:transform: the option {k} is not a map")));
            }
        }
    }
    if let Some(v) = get("xslt-version") {
        if !matches!(v.as_slice(), [Item::Atomic(xdm::AtomicValue::Integer(_) | xdm::AtomicValue::Decimal(_) | xdm::AtomicValue::DerivedInteger(..))]) {
            return Err(XdmError::new("XPTY0004", "fn:transform: xslt-version is not an xs:decimal"));
        }
    }
    for k in ["delivery-format", "base-output-uri", "stylesheet-base-uri"] {
        if let Some(v) = get(k) {
            if string_option(&v).is_none() {
                return Err(XdmError::new("XPTY0004", format!("fn:transform: the option {k} is not an xs:string")));
            }
        }
    }
    // requested-properties: one processor, which has its own (FOXT0001)
    if let Some(v) = get("requested-properties") {
        if let [Item::Map(rp)] = v.as_slice() {
            for (k, v) in rp.entries.iter() {
                let Some(name) = qname_wire(k) else { continue };
                let want = match v.as_slice() {
                    [Item::Atomic(xdm::AtomicValue::Boolean(b))] => if *b { "yes".to_string() } else { "no".to_string() },
                    [Item::Atomic(a)] => a.string_value(),
                    _ => String::new(),
                };
                let local = name.strip_prefix(&format!("Q{{{}}}", super::XSL_NS)).unwrap_or("");
                if local == "version" {
                    continue;
                }
                let have = super::functions::SYSTEM_PROPERTIES.iter().find(|(n, _)| *n == local).map(|(_, v)| *v).unwrap_or("");
                if want != have {
                    return Err(XdmError::new("FOXT0001", format!("fn:transform: the requested property {name} = {want:?}; this processor's is {have:?}")));
                }
            }
        }
    }
    let stylesheet_options = ["stylesheet-location", "stylesheet-node", "stylesheet-text", "package-name", "package-location", "package-node", "package-text"];
    let given: Vec<&str> = stylesheet_options.iter().copied().filter(|k| has(k)).collect();
    if given.len() != 1 {
        return Err(foxt0002(format!("exactly one stylesheet option must be supplied, got {given:?}")));
    }
    if given[0].starts_with("package") {
        return Err(crate::plan::not_yet_error("xslt", "fn:transform's packages"));
    }
    let format = get("delivery-format").and_then(|v| string_option(&v)).unwrap_or_else(|| "document".into());
    if !matches!(format.as_str(), "document" | "serialized" | "raw") {
        return Err(foxt0002(format!("delivery-format {format:?}")));
    }
    let base_output = get("base-output-uri").and_then(|v| string_option(&v));
    let static_base = d.base.borrow().clone().unwrap_or_default();
    let resolve = |h: &str| if crate::docs::has_scheme(h) || static_base.is_empty() { h.to_string() } else { rt::resolve_reference(h, &static_base) };
    let given_base = get("stylesheet-base-uri").and_then(|v| string_option(&v)).map(|b| resolve(&b));
    // static parameters, compiled in
    let static_params = params_of(get("static-params"))?;
    let mut statics = Vec::new();
    for (n, v) in &static_params {
        let atoms: Vec<xdm::AtomicValue> = crate::funcs::atomize(v.clone())?.into_iter().filter_map(|i| match i {
            Item::Atomic(a) => Some(a),
            _ => None,
        }).collect();
        statics.push((n.clone(), atoms));
    }
    // the stylesheet, its text and its base
    let sheet = match given[0] {
        "stylesheet-location" => {
            let loc = get("stylesheet-location").and_then(|v| string_option(&v)).ok_or_else(|| foxt0002("stylesheet-location is not a string"))?;
            let uri = resolve(&loc);
            let bytes = fetch(d, &uri).ok_or_else(|| foxt0002(format!("no stylesheet at {uri}")))?;
            let text = super::compile::decode(&bytes).ok_or_else(|| foxt0002(format!("{uri} is not text")))?;
            compile_fetching(&text, given_base.as_deref().unwrap_or(&uri), d, &statics)?
        }
        "stylesheet-node" => {
            let v = get("stylesheet-node").unwrap_or_default();
            let [Item::Node(n)] = v.as_slice() else { return Err(XdmError::new("XPTY0004", "fn:transform: stylesheet-node is not one node")) };
            let base = given_base.clone().or_else(|| rt::fn_base_uri_body(&[Item::Node(*n)]).ok().and_then(|v| v.first().map(|i| i.string_value().unwrap_or_default()))).filter(|b| !b.is_empty()).unwrap_or_else(|| static_base.clone());
            let mut b = Builder::new();
            rt::copy_of(&mut b, &[Item::Node(*n)]);
            let doc = b.finish();
            let p = xdm::serialize::SerializationParams { omit_xml_declaration: true, ..xdm::serialize::SerializationParams::default() };
            let text = xdm::serialize::serialize_xml(&doc.root(), &p);
            compile_fetching(&text, &base, d, &statics)?
        }
        _ => {
            let text = get("stylesheet-text").and_then(|v| string_option(&v)).ok_or_else(|| XdmError::new("XPTY0004", "fn:transform: stylesheet-text is not a string"))?;
            compile_fetching(&text, given_base.as_deref().unwrap_or(""), d, &statics)?
        }
    };
    // the invocation (F&O 3.1 §16.3.2's combinations)
    if has("initial-function") && !has("function-params") {
        return Err(foxt0002("initial-function needs function-params"));
    }
    if !has("initial-function") && has("initial-template") && has("initial-mode") {
        return Err(foxt0002("initial-template and initial-mode are mutually exclusive"));
    }
    if !has("initial-function") && !has("initial-template") && has("source-node") && has("initial-match-selection") {
        return Err(foxt0002("source-node and initial-match-selection are mutually exclusive"));
    }
    let qname_option = |k: &str| -> XdmResult<Option<String>> {
        match get(k).as_deref() {
            None => Ok(None),
            Some([Item::Atomic(a)]) => qname_wire(a).map(Some).ok_or_else(|| XdmError::new("XPTY0004", format!("fn:transform: {k} is not an xs:QName"))),
            Some(_) => Err(XdmError::new("XPTY0004", format!("fn:transform: {k} is not one xs:QName"))),
        }
    };
    let source = match get("source-node").as_deref() {
        None => None,
        Some([Item::Node(n)]) => Some(*n),
        Some(_) => return Err(XdmError::new("XPTY0004", "fn:transform: source-node is not one node")),
    };
    let inner = {
        let mut x = Dyn::empty();
        x.arena = d.arena;
        x.docs = d.docs;
        *x.declared.borrow_mut() = d.declared.borrow().clone();
        *x.reads.borrow_mut() = d.reads.borrow().clone();
        *x.loaded.borrow_mut() = d.loaded.borrow().clone();
        x.xml11.set(d.xml11.get());
        // the host's limits are the caller's, what is left of them
        d.meter.lend(&x.meter)?;
        x.recursion.enter_from(&d.recursion);
        *x.xsl.messages.borrow_mut() = d.xsl.messages.borrow().clone();
        x
    };
    // the source: its tree stripped as the stylesheet says; the global
    // context item the root of the tree containing it (F&O 3.1 §16.3.2)
    let (global, selection) = match source {
        Some(n) => {
            let mut root = n;
            while let Some(p) = root.parent() {
                root = p;
            }
            let stripped = if root.kind() == xdm::NodeKind::Document { strip(&sheet, root.document(), &inner).root_ref() } else { root };
            // stripped, it is the document at its URI still
            inner.loaded.borrow_mut().values_mut().filter(|l| std::ptr::eq(**l, root.document())).for_each(|l| *l = stripped.document());
            let sel = if n.is_same(&root) && !has("global-context-item") { None } else if n.is_same(&root) { Some(vec![Item::Node(stripped)]) } else { Some(vec![Item::Node(n)]) };
            (Some(Item::Node(stripped)), sel)
        }
        None => (None, None),
    };
    let global = match get("global-context-item") {
        Some(v) => v.into_iter().next(),
        None => global,
    };
    let mut params = params_of(get("stylesheet-params"))?;
    params.extend(static_params);
    let mut inv = Invocation { source: global, selection, params, template_params: params_of(get("template-params"))?, tunnel_params: params_of(get("tunnel-params"))?, raw: format == "raw", nested: true, ..Invocation::default() };
    inv.mode = qname_option("initial-mode")?;
    if let Some(f) = qname_option("initial-function")? {
        let args: Vec<Seq<'d>> = match get("function-params").as_deref() {
            Some([Item::Array(a)]) => a.iter().cloned().collect(),
            _ => return Err(XdmError::new("XPTY0004", "fn:transform: function-params is not an array")),
        };
        inv.function = Some((f, args));
    } else if let Some(t) = qname_option("initial-template")? {
        inv.template = Some(t);
    } else if let Some(s) = get("initial-match-selection") {
        inv.selection = Some(s);
    } else if source.is_none() {
        inv.template = Some(format!("Q{{{}}}initial-template", super::XSL_NS));
    }
    if inv.selection.is_none() && inv.template.is_none() && inv.function.is_none() && inv.source.is_none() {
        return Err(XdmError::new("XTDE0044", "fn:transform: no initial match selection"));
    }
    let out = run(&sheet, &inner, inv);
    d.meter.settle(&inner.meter);
    let out = out?;
    // a nested transformation's notices are the outer one's too
    d.xsl.noticed.borrow_mut().extend(sheet.noticed(&out.notices));
    // the result map: the principal result under the base output URI or
    // "output", each secondary result under its absolute URI
    let arena = d.arena.ok_or_else(|| XdmError::new("XDMK0001", "no arena"))?;
    // serialization-params `override or augment' the unnamed output
    // definition, as a lower-precedence xsl:output is overridden: the
    // QName lists and character maps augmented, the rest replaced
    let principal_params = match get("serialization-params").as_deref() {
        Some([Item::Map(sp)]) => {
            let mut base = out.params.clone();
            let mut rest = Vec::new();
            for (k, v) in crate::serfn::map_params(sp)? {
                match (k.as_str(), v) {
                    ("cdata-section-elements", crate::serfn::Val::QNames(q)) => base.cdata.extend(q),
                    ("suppress-indentation", crate::serfn::Val::QNames(q)) => base.suppress.extend(q),
                    ("use-character-maps", crate::serfn::Val::CharMap(m)) => {
                        for (c, s) in m {
                            base.character_map.retain(|(x, _)| *x != c);
                            base.character_map.push((c, s));
                        }
                    }
                    (_, v) => rest.push((k, v)),
                }
            }
            base.with(rest)?
        }
        _ => out.params.clone(),
    };
    let deliver = |tree: &Rc<Document>, params: &crate::serfn::Params| -> XdmResult<Seq<'d>> {
        match format.as_str() {
            "serialized" => Ok(rt::string(&crate::serfn::serialize_document_checked(tree, params)?)),
            _ => Ok(vec![Item::Node(arena.alloc(Rc::clone(tree)).root_ref())]),
        }
    };
    let post = get("post-process").and_then(|v| v.into_iter().next());
    let mut entries: Vec<(String, Seq<'d>)> = Vec::new();
    let principal_empty = out.tree.as_ref().is_some_and(|t| t.root_ref().children().next().is_none()) || (out.tree.is_none() && out.raw.is_empty());
    if !(principal_empty && !out.secondary.is_empty() && !out.principal_written) {
        let v = match &out.tree {
            Some(t) => deliver(t, &principal_params)?,
            None => out.raw.clone(),
        };
        entries.push((base_output.clone().unwrap_or_else(|| "output".into()), v));
    }
    for (href, tree, params) in &out.secondary {
        let key = match &base_output {
            Some(b) => rt::resolve_reference(href, b),
            None => href.clone(),
        };
        entries.push((key, deliver(tree, params)?));
    }
    let mut map = rt::XMap::default();
    for (k, v) in entries {
        let v = match &post {
            Some(f) => crate::ctx::call_item(f, vec![rt::string(&k), v], cx)?,
            None => v,
        };
        map.entries.push((xdm::AtomicValue::string(&k), v));
    }
    Ok(vec![rt::map_item(map)])
}
