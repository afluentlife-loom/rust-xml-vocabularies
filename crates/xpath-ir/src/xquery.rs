//! XQuery 3.1 evaluation (plan-0032): a QT3 XQuery case's TEXT read by the
//! parser (crates/xquery-parser, through [`crate::parse::parity`]'s
//! members, which plan-0030 holds equal to the export's on every row), its
//! module compiled in the case's static context and evaluated in its
//! environment, and its result judged by the universe's judge.
//!
//! A row of qt3-xquery-cases.json (version 4) is a version-3 case with the
//! module's members beside it; [`row_case`] keeps the version-3 part, so
//! [`Case::decode`] and [`crate::judge`] serve both exports unchanged. The
//! row's own "ir" and "prolog" are NOT read: the members come from the
//! text.

use crate::ctx::Dyn;
use crate::ir::{Case, Expect, Ir};
use crate::json::Json;
use crate::judge::{accepts_value, describe, joined, judge_error, judge_loaded, load_environment, not_yet, satisfies, JudgeError, Judging, Suite, Verdict};
use crate::ctx::{Cx, Frame};
use crate::plan::{CompileError, Expr, StaticContext};
use crate::types::SeqType;
use crate::xqeval::{compile_expr, compile_function, UserFn};
use std::rc::Rc;
use std::sync::Arc;
use xdm::rt::{Focus, Item, Seq};
use xdm::{XdmError, XdmResult};
use xdm::arena::TreeArena;
use xdm::rt;

/// The members of a row the version-3 decoder reads, in its order.
const V3_KEYS: &[&str] = &["name", "set", "expr", "env", "base", "xpath10", "default-collation", "dependencies", "reads"];

/// ROW without its XQuery members: a version-3 case whose "ir" is null
/// (the module is read from "expr").
pub fn row_case(row: &Json) -> Json {
    let mut m: Vec<(String, Json)> = V3_KEYS.iter().filter_map(|k| row.get(k).map(|v| (k.to_string(), v.clone()))).collect();
    m.push(("ir".into(), Json::Null));
    m.push(("expect".into(), row.get("expect").cloned().unwrap_or(Json::Null)));
    if let Some(u) = row.get("unsupported") {
        m.push(("unsupported".into(), u.clone()));
    }
    Json::Obj(m)
}

/// A main module's members as the parser writes them (MODULE-JSON-FIELDS):
/// the generation its version declaration selects, the prolog's namespace
/// bindings, the settings, the declarations, the external variables'
/// names, the body.
#[derive(Clone, Debug, Default)]
pub struct Members {
    /// The module's "language" member: MAIN-MODULE-LANGUAGE-STAMP's
    /// generation, "4.0" for a main module that declares `xquery version
    /// "4.0"' (DECLARED-LANGUAGE-VERSION), else None.
    pub language: Option<String>,
    pub namespaces: Vec<(String, String)>,
    pub settings: Vec<(String, Json)>,
    pub library: Option<Json>,
    pub prolog: Vec<Json>,
    pub externals: Vec<String>,
    pub body: Option<Json>,
    /// cl plan-0517: the body's category under XQUF 3.0's rules
    /// (xquery_parser::categories) — `simple', `updating', or the static
    /// error the rules raise (XUST0001), judged where CL's walker raises
    /// it, as the query is evaluated.
    pub category: Option<String>,
}

impl Members {
    pub fn of(members: Vec<(String, Json)>) -> Members {
        let mut m = Members::default();
        for (k, v) in members {
            match k.as_str() {
                "namespaces" => {
                    m.namespaces = v
                        .as_arr()
                        .unwrap_or(&[])
                        .iter()
                        .filter_map(|p| match p.as_arr() {
                            Some([Json::Str(a), Json::Str(b)]) => Some((a.clone(), b.clone())),
                            _ => None,
                        })
                        .collect()
                }
                "settings" => {
                    if let Json::Obj(s) = v {
                        m.settings = s;
                    }
                }
                "language" => m.language = v.as_str().map(str::to_string),
                "library" => m.library = Some(v),
                "prolog" => m.prolog = v.as_arr().map(<[Json]>::to_vec).unwrap_or_default(),
                "externals" => m.externals = v.as_arr().unwrap_or(&[]).iter().filter_map(|e| e.as_str().map(str::to_string)).collect(),
                "ir" => m.body = (v != Json::Null).then_some(v),
                "xquf-category" => m.category = v.as_str().map(str::to_string),
                _ => {}
            }
        }
        m
    }

    pub fn setting(&self, key: &str) -> Option<&Json> {
        self.settings.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Is the run of this main module a 4.0 run, its host's generation
    /// HOST_40? The engine's EVAL-LANGUAGE-VERSION binds
    /// CK:*LANGUAGE-VERSION* to :4.0 over a module its version declaration
    /// stamps (MAIN-MODULE-LANGUAGE-STAMP), and DECLARED-LANGUAGE-VERSION
    /// stamps "4.0" alone: spec:xquery-40#id-version-declaration “Version
    /// Declaration”, `The version number "4.0" indicates the intent that
    /// the module be processed by an XQuery 4.0 processor', and a module
    /// declaring "1.0", "3.0" or "3.1" `processed using the syntax and
    /// semantics of the XQuery 4.0 specification, or the rules of the
    /// relevant earlier version' as the implementation defines — the
    /// engine's choice is its host's generation. So the host's flag and the
    /// declaration meet as an OR: either selects 4.0, neither deselects it.
    /// A library is read under its own declaration and run under its
    /// importer's generation, this. Until cl plan-0368 (decision 612) the
    /// run's generation was the host's flag alone, and under a 3.1 host a
    /// main module declaring 4.0 was read as 4.0 and run as 3.1 (cl
    /// plan-0366's 7 cells).
    pub fn run_40(&self, host_40: bool) -> bool {
        host_40 || self.language.as_deref() == Some("4.0")
    }
}

/// The census bucket a row is counted in (plan-0032 H2): the first its
/// features reach, in this order.
pub fn bucket(row: &Json, m: &Members) -> &'static str {
    fn heads(j: &Json, out: &mut Vec<String>) {
        match j {
            Json::Obj(ms) => {
                if let Some(Json::Str(h)) = j.get("h") {
                    out.push(h.clone());
                }
                ms.iter().for_each(|(_, v)| heads(v, out));
            }
            Json::Arr(a) => a.iter().for_each(|v| heads(v, out)),
            _ => {}
        }
    }
    let mut hs = Vec::new();
    if let Some(b) = &m.body {
        heads(b, &mut hs);
    }
    m.prolog.iter().for_each(|p| heads(p, &mut hs));
    let has = |h: &str| hs.iter().any(|x| x == h);
    if row.get("modules").is_some_and(|ms| ms.as_arr().is_some_and(|a| !a.is_empty())) {
        "modules"
    } else if has("attrs") || has("content") || has("pi") || has("document") || has("prefix-expr") || (has("namespace") && has("uri")) || has("comment") && !has("kind-test") || has("text") && has("value") {
        "constructors"
    } else if !m.prolog.is_empty() || !m.settings.is_empty() {
        "prolog"
    } else if has("flwor") {
        "flwor"
    } else if has("typeswitch") || has("switch") || has("try") {
        "control"
    } else {
        "xpath-only"
    }
}

/// What a run needs beside the suite: the export's environments, as
/// [`crate::parse::parity::xquery_members`] reads a row's static context
/// from them, and its documents (a library module's text).
pub struct XqSuite {
    pub suite: Suite,
    pub doc: Json,
    /// cl plan-0517: the host's digest of a base's canonical text, what an
    /// update row's lists name their bases by (crate::pul): the text itself
    /// unless the host supplies a hash (the xforms tests' SHA-256, so a
    /// list is the export's byte for byte).
    pub digest: fn(&[u8]) -> String,
}

impl XqSuite {
    pub fn of(export: &crate::export::Export) -> Result<XqSuite, crate::ir::DecodeError> {
        let suite = Suite::of(export)?;
        let mut doc = vec![("environments".into(), Json::Obj(export.environments.clone()))];
        // cl plan-0603: an update export's texts read with the facility on,
        // as CL evaluates every update row (EXTENSION-LOADED-P
        // :xquery-update): each function test marked with what its updating
        // function assertion admits (XQUF 3.0 §2.3.2), which the matcher asks
        if let Some(format) = export.header.iter().find(|(k, _)| k == "format").filter(|(_, v)| v.as_str() == Some("xquf-cases")) {
            doc.push(format.clone());
        }
        Ok(XqSuite { suite, doc: Json::Obj(doc), digest: crate::update::text_digest })
    }
}

/// One row, start to finish, on the caller's stack (run it on a thread
/// sized for the parser: [`crate::parse::STACK`]).
pub fn run_row(xs: &XqSuite, row: &Json) -> (Verdict, &'static str) {
    let (v, b, _) = run_row_traced(xs, row);
    (v, b)
}

/// cl plan-0517: an update row's state across its texts — its sources
/// LIVE, as the qt4 driver's mutable sources are, and what each list its
/// texts applied left.
struct UpdateRow {
    /// The environment's sources in order (a list's base `source' indexes
    /// these, pul-wire's XQUF-CASE-SOURCES): a `.' or `$' source not
    /// validated, its URI, its live tree once read and whether a list has
    /// edited it; None for any other.
    sources: std::cell::RefCell<Vec<Option<(String, Option<crate::pul::XNode>, bool)>>>,
    /// The first `$' source: the context item of a multi-step row whose
    /// environment names no `.' source, as the CL driver binds it
    /// (test/qt3-driver.lisp: `a multi-step case's later queries read the
    /// updated source as `.' when the environment names no `.' source').
    context_from: Option<usize>,
    trace: std::cell::RefCell<Vec<crate::update::ListTrace>>,
}

impl UpdateRow {
    fn of(suite: &Suite, case: &Case, row: &Json) -> UpdateRow {
        let env = case.v2.as_ref().and_then(|v| v.env.as_ref()).and_then(|id| suite.envs.get(id));
        let sources: Vec<_> = env.map(|e| e.sources.as_slice()).unwrap_or(&[]).iter().map(|s| {
            let bound = s.role.as_deref().is_some_and(|r| r == "." || r.starts_with('$'));
            let validated = s.validation.as_deref().is_some_and(|v| v == "strict" || v == "lax");
            let file = s.file.as_ref().filter(|_| bound && !validated)?;
            Some((s.uri.clone().unwrap_or_else(|| format!("{}{}", suite.virtual_root, file)), None, false))
        }).collect();
        let roles: Vec<Option<&str>> = env.map(|e| e.sources.iter().map(|s| s.role.as_deref()).collect()).unwrap_or_default();
        let multi = row.get("steps").and_then(Json::as_arr).is_some_and(|a| !a.is_empty());
        let context_from = if multi && !roles.contains(&Some(".")) { roles.iter().position(|r| r.is_some_and(|r| r.starts_with('$'))) } else { None };
        UpdateRow { sources: std::cell::RefCell::new(sources), context_from, trace: std::cell::RefCell::default() }
    }
}

/// [`run_row`], with what each list the row's texts applied left (cl
/// plan-0517): an update row's (one with `updates') sources are LIVE —
/// read once for the row and kept through its texts — and each updating
/// text is evaluated to its pending update list, then applied before the
/// next text reads them (XQUF 3.0 §2.5).
pub fn run_row_traced(xs: &XqSuite, row: &Json) -> (Verdict, &'static str, Vec<crate::update::ListTrace>) {
    let (v, b, update) = run_row_in(xs, row);
    (v, b, update.map(|u| u.trace.into_inner()).unwrap_or_default())
}

fn run_row_in(xs: &XqSuite, row: &Json) -> (Verdict, &'static str, Option<UpdateRow>) {
    // cl plan-0573: an update row runs as CL's export ran it — fn:put's
    // writer present and its trust admitting nothing (the AFTERs' `grant':
    // false; CL's DOM:*TRUST-EXPATH-FILE* NIL), so a put is FODC0016 — unless
    // the caller has installed a host of its own
    if row.get("updates").is_some() && xdm::host::installed().is_none() {
        return xdm::host::with_host(std::sync::Arc::new(ExportHost), || run_row_here(xs, row));
    }
    run_row_here(xs, row)
}

/// The host an update row runs under (cl plan-0573): the target's own for
/// everything, and a writer that admits no put — the trust CL's export was
/// made under, which its AFTERs state (`grant': false).
pub struct ExportHost;

struct AdmitsNothing;

impl xdm::host::Writer for AdmitsNothing {
    fn admits(&self, _location: &str) -> bool {
        false
    }

    fn write(&self, location: &str, _text: &str) -> Result<(), String> {
        Err(format!("{location}: the host admits no put"))
    }
}

impl xdm::host::Host for ExportHost {
    fn read(&self, location: &str) -> Result<Vec<u8>, String> {
        xdm::host::target_host().read(location)
    }

    fn canonical(&self, location: &str) -> Option<String> {
        xdm::host::target_host().canonical(location)
    }

    fn now(&self) -> xdm::host::Now {
        xdm::host::target_host().now()
    }

    fn elapsed(&self) -> xdm::host::Moment {
        xdm::host::target_host().elapsed()
    }

    fn var(&self, name: &str) -> Option<String> {
        xdm::host::target_host().var(name)
    }

    fn deep(&self, name: &str, bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()> {
        xdm::host::target_host().deep(name, bytes, body)
    }

    fn descent_bound(&self) -> Option<usize> {
        xdm::host::target_host().descent_bound()
    }

    fn writer(&self) -> Option<&dyn xdm::host::Writer> {
        Some(&AdmitsNothing)
    }
}

fn run_row_here(xs: &XqSuite, row: &Json) -> (Verdict, &'static str, Option<UpdateRow>) {
    let case = match Case::decode(&row_case(row)) {
        Ok(c) => c,
        Err(e) => return (crate::judge::decode_not_yet(&e), "xpath-only", None),
    };
    // cl plan-0500 (decision 811): the row's `unsupported' is read BEFORE
    // its text, as Swift's harness reads it — the export says the row is not
    // judged here, so no step and no `expr' is read; until this the reader's
    // refusal of the text came first (cl plan-0490 F3: 4 rows, assert-deep-eq
    // read as `copy modify'). The census bucket is still the text's where it
    // reads (plan-0032 H2): it counts the row, it does not judge it.
    if let Some(reason) = case.v2.as_ref().and_then(|v| v.unsupported.as_ref()) {
        let b = crate::parse::parity::xquery_members_in(&xs.doc, row, xs.suite.xp40).map_or("xpath-only", |m| bucket(row, &Members::of(m)));
        return (not_yet("export", reason.clone()), b, None);
    }
    // a qt4tests case is read as XQuery 4.0, the language it is written in
    // (the suite's flag, from the export's corpus; cl plan-0346, decision 565)
    let members = match crate::parse::parity::xquery_members_in(&xs.doc, row, xs.suite.xp40) {
        Ok(m) => Members::of(m),
        Err(e) => return (refused(e), "xpath-only", None),
    };
    let b = bucket(row, &members);
    // the row's "modules" say which file holds a library module's
    // namespace (the export's location table; each file is read from its
    // text)
    let row_modules = row.get("modules").and_then(Json::as_arr).unwrap_or(&[]);
    let update = row.get("updates").is_some().then(|| UpdateRow::of(&xs.suite, &case, row));
    // cl plan-0490 (decision 791): a multi-step row (the update export's
    // `steps', the qt4 catalogue's upd/ cases) runs each earlier query
    // first, in order, each its own query over the row's sources, as the
    // CL driver's EVAL-QT3-XQUERY-CASE does (*QT3-UPDATE-STEPS*): a step
    // refused decides the row by that refusal, and `an error one raises is
    // the case's'. Only `expr' is judged. Until this a runner read `expr'
    // alone, over sources no step had touched (cl plan-0477 F2).
    for (i, step) in row.get("steps").and_then(Json::as_arr).unwrap_or(&[]).iter().enumerate() {
        let Some(text) = step.as_str() else { return (not_yet("export", format!("step {} is not a text", i + 1)), b, update) };
        let Json::Obj(mut members) = row.clone() else { return (not_yet("export", "a row that is not an object"), b, update) };
        members.retain(|(k, _)| k != "expr");
        members.push(("expr".into(), Json::Str(text.into())));
        let step_members = match crate::parse::parity::xquery_members_in(&xs.doc, &Json::Obj(members), xs.suite.xp40) {
            Ok(m) => Members::of(m),
            Err(e) => return (refused(e), b, update),
        };
        if let Some(v) = run_module(xs, &case, &step_members, row_modules, true, update.as_ref()) {
            return (v, b, update);
        }
    }
    let v = run_module(xs, &case, &members, row_modules, false, update.as_ref()).expect("a judged query has a verdict");
    (v, b, update)
}

/// A reading the reader refused, E its message: not yet by the XQuery
/// Update Facility's name when it is a form of the facility (the reader's
/// `xquf-eval' code, cl plan-0490), else not yet `parse'.
fn refused(e: String) -> Verdict {
    match e.strip_prefix(crate::parse::actions::XQUF_EVAL).and_then(|k| k.strip_prefix(": ")) {
        Some(form) => not_yet(crate::plan::XQUF_EVAL.0, form),
        None => not_yet("parse", e),
    }
}

/// The code of the static error the reader wrote for a text it refused (a
/// `static-error' IR, [`crate::parse::parity`]), else None.
fn reader_static_error(body: &Json) -> Option<&str> {
    if body.get("h").and_then(Json::as_str) != Some("static-error") {
        return None;
    }
    Some(body.get("a").and_then(Json::as_arr).and_then(|a| a.first()).and_then(Json::as_str).unwrap_or("XPST0003"))
}

/// EXPECT with each serialization-error read as an error: serializing the
/// result is the processor's work, and its raise is the query's (the CL
/// driver's reading, test/qt3-driver.lisp X7).
fn errorish(e: &Expect) -> Expect {
    match e {
        Expect::SerializationError(c) => Expect::Error(c.clone()),
        Expect::AllOf(ps) => Expect::AllOf(ps.iter().map(errorish).collect()),
        Expect::AnyOf(ps) => Expect::AnyOf(ps.iter().map(errorish).collect()),
        other => other.clone(),
    }
}

/// The main module M of CASE run, and judged — or, as a STEP of a
/// multi-step row (cl plan-0490), run and judged only when it ends the row:
/// None when the step ran to a value. A row of an upd/ set is not yet by
/// what its text holds (the reader's refusal by name, [`run_row`]), no
/// longer by its set (cl plan-0490, decision 791: the set rule of cl
/// plan-0368 named every upd/ row `xquf-eval' before its text was read).
fn run_module(xs: &XqSuite, case: &Case, m: &Members, row_modules: &[Json], step: bool, update: Option<&UpdateRow>) -> Option<Verdict> {
    let mut ran = false;
    let v = judge_module(xs, case, m, row_modules, step.then_some(&mut ran), update);
    (!ran).then_some(v)
}

/// [`run_module`]'s run: RAN, given for a step, is set when the step's
/// evaluation gave a value, which is then not judged.
fn judge_module(xs: &XqSuite, case: &Case, m: &Members, row_modules: &[Json], ran: Option<&mut bool>, update: Option<&UpdateRow>) -> Verdict {
    let suite = &xs.suite;
    if let Some(reason) = case.v2.as_ref().and_then(|v| v.unsupported.as_ref()) {
        return not_yet("export", reason.clone());
    }
    let Some(expect) = &case.expect else { return not_yet("export", "no expect") };
    let as_errors = errorish(expect);
    if m.library.is_some() {
        return not_yet("module", "a library module as the query");
    }
    let Some(body) = &m.body else { return not_yet("module", "no body") };
    // cl plan-0500 (decision 811): a static error the reader wrote is judged
    // BEFORE the row's environment is loaded, as the CL driver's
    // EVAL-QT3-XQUERY-CASE parses each query (XQ:PARSE-XQUERY) before it
    // binds the case's schemas; until this the environment came first, and a
    // schema environment's not yet hid the reader's refusal (cl plan-0490
    // F3: revalidate-vallax-ins-003's XUST0026)
    if let Some(code) = reader_static_error(body) {
        return judge_error(&XdmError::new(code, "the CL parser refused the expression"), expect);
    }
    rt::current_datetime_reset();
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    if let Some(q) = crate::ctx::case_quota() {
        if let Err(e) = d.meter.arm(q) {
            return not_yet("quota", e);
        }
    }
    d.arena = Some(&arena);
    d.docs = Some(suite);
    *d.module_table.borrow_mut() = module_table(row_modules);
    // cl plan-0517: an update row's sources a list has edited are read as
    // their live trees, each a Document built back from its tree (the
    // bridge); a source no list has edited is read as it was parsed
    for (uri, tree, edited) in update.map(|u| u.sources.borrow().clone()).unwrap_or_default().into_iter().flatten() {
        if let (true, Some(t)) = (edited, tree) {
            match crate::update::document_of(&t, &uri) {
                Ok(doc) => {
                    d.loaded.borrow_mut().insert(uri, arena.alloc(doc));
                }
                Err(e) => return not_yet("xquf-live", format!("{uri}: {}", e.message)),
            }
        }
    }
    // the run's generation: the host's, or 4.0 where the module declares it
    let xp40 = m.run_40(suite.xp40);
    d.xp40.set(xp40);
    // the QT4 corpus's cases with EXPath Binary, which the engine loads
    // beside them (CALL-WITH-QT4-CORPUS; cl plan-0353 G2)
    let mut sc = StaticContext { xquery: true, xp40, expath_binary: suite.xp40, ..StaticContext::default() };
    let mut context = match case.v2.as_ref() {
        None => None,
        Some(v) => match load_environment(suite, case, v, &d, &mut sc) {
            Ok(c) => c,
            Err(verdict) => return judge_loaded(verdict, expect),
        },
    };
    // cl plan-0517: the live sources as this text reads them, each one's
    // tree taken the first time it is read
    let live: Vec<Option<&xdm::Document>> = match update {
        None => Vec::new(),
        Some(u) => u
            .sources
            .borrow_mut()
            .iter_mut()
            .map(|src| {
                let (uri, tree, _) = src.as_mut()?;
                let doc: &xdm::Document = d.loaded.borrow().get(uri.as_str()).copied()?;
                if tree.is_none() {
                    *tree = Some(crate::pul::XNode::of_node_ref(doc.root_ref(), true));
                }
                Some(doc)
            })
            .collect(),
    };
    if context.is_none() {
        if let Some(i) = update.and_then(|u| u.context_from) {
            context = live.get(i).copied().flatten().map(|doc| Item::Node(doc.root_ref()));
        }
    }
    let body = match Ir::decode(body) {
        Ok(b) => b,
        Err(crate::ir::DecodeError::UnsupportedHead(h)) if h.starts_with("xquf-") => return not_yet(crate::plan::XQUF_EVAL.0, h),
        Err(crate::ir::DecodeError::UnsupportedHead(h)) => return not_yet("head", h),
        Err(e) => return not_yet("decode", format!("{e:?}")),
    };
    let base = d.base.borrow().clone();
    let module = match load_modules(&xs.suite, xp40, case, m, row_modules, base.as_deref()) {
        Ok(module) => module,
        Err(Ok(v)) => return v,
        Err(Err(e)) => return judge_error(&e, expect),
    };
    if let Err(r) = apply_settings(m, &module, &d, &mut sc) {
        return match r {
            Ok(v) => v,
            Err(e) => judge_error(&e, expect),
        };
    }
    let compiled = match compile_module(&module, &body, &mut sc) {
        Ok(c) => c,
        Err(CompileError::NotYet { bucket, key }) => return not_yet(bucket, key),
        Err(CompileError::Static(e)) => return judge_error(&e, expect),
    };
    // the output declarations are checked statically (SEPM0016 for a
    // value the parameter cannot take)
    if let Err(e) = crate::serfn::check_declared(&serialization_params(m)) {
        return judge_error(&e, &as_errors);
    }
    // cl plan-0517: XQUF 3.0's category rules, judged where CL's walker
    // raises them, as the query is evaluated (XQUF-QUERY-EXTENT); an
    // updating module is evaluated with a pending update list — and since
    // cl plan-0573 every query of an update row, as the CL engine evaluates
    // each in a snapshot of its own while the facility is on (a call of an
    // updating function a library declares, which the walker does not see,
    // adds to it)
    match m.category.as_deref() {
        Some("updating") => *d.updates.borrow_mut() = Some(Vec::new()),
        Some("simple") | None => {
            if update.is_some() {
                *d.updates.borrow_mut() = Some(Vec::new());
            }
        }
        Some(code) => return judge_error(&XdmError::new(code, "an updating expression where XQUF 3.0's category rules prohibit one"), expect),
    }
    // cl plan-0534: an update row's copy modify lists recorded as they are
    // applied, its bases named by the host's digest
    if update.is_some() {
        *d.copy_lists.borrow_mut() = Some((xs.digest, Vec::new()));
    }
    let mut result = run_compiled(&compiled, context, &d);
    if let (Some(u), Some((_, traces))) = (update, d.copy_lists.borrow_mut().take()) {
        u.trace.borrow_mut().extend(traces);
    }
    // cl plan-0517: the list the evaluation built, written as the receiver's
    // (the bridge) and applied all or nothing to the live sources before
    // anything later reads them (XQUF 3.0 §2.5); its error is the query's.
    // cl plan-0573: made in the main module's revalidation mode (XQUF 3.0
    // §2.5's `(b)'); a strict or lax list is owed to CL (cl plan-0522) and
    // refused unreceived, as the device refuses it (cl plan-0529), after it
    // is traced; a put goes to the host's writer, refused by name where the
    // host has none
    let pending = d.updates.borrow_mut().take().unwrap_or_default();
    if result.is_ok() && !pending.is_empty() {
        let trees: Vec<Option<crate::pul::XNode>> = update.map(|u| u.sources.borrow().iter().map(|s| s.as_ref().and_then(|(_, t, _)| t.clone())).collect()).unwrap_or_default();
        let (list, roots) = crate::update::list_of(&pending, &live, &trees, sc.copy_namespaces.1, sc.revalidation, &xs.digest);
        let mut after = roots.clone();
        let admits = |u: &str| xdm::host::admits(u).unwrap_or(false);
        let grant: Option<&dyn Fn(&str) -> bool> = if xdm::host::has_writer() { Some(&admits) } else { None };
        let (error, trees) = match crate::pul::apply_granted(&list, &mut after, &xs.digest, grant) {
            Ok(puts) => {
                for p in &puts {
                    if let Some(Err(e)) = xdm::host::write(&p.uri, &p.text) {
                        return not_yet("xquf-put", format!("{}: {e}", p.uri));
                    }
                }
                if let Some(u) = update {
                    let mut sources = u.sources.borrow_mut();
                    for (b, t) in list.bases.iter().zip(&after) {
                        if let Some(Some(src)) = b.source.and_then(|i| sources.get_mut(i)) {
                            src.1 = Some(t.clone());
                            src.2 = true;
                        }
                    }
                }
                (None, after)
            }
            Err(crate::pul::PulError::Code(code, message)) => {
                result = Err(XdmError::new(code, message));
                (Some(code.to_string()), roots)
            }
            Err(e @ (crate::pul::PulError::NotReceived(_) | crate::pul::PulError::Ungranted(_))) => {
                let (bucket, m) = match &e {
                    crate::pul::PulError::NotReceived(m) => (crate::pul::OWED_UNRECEIVED, m),
                    crate::pul::PulError::Ungranted(m) => (crate::pul::PUT_UNGRANTED, m),
                    _ => unreachable!("matched"),
                };
                if let Some(u) = update {
                    u.trace.borrow_mut().push(crate::update::ListTrace { list: list.encode(), error: Some(bucket.to_string()), trees: roots });
                }
                return not_yet(bucket, m.clone());
            }
            Err(e) => return not_yet("xquf-apply", format!("{e:?}")),
        };
        if let Some(u) = update {
            u.trace.borrow_mut().push(crate::update::ListTrace { list: list.encode(), error, trees });
        }
    }
    if let (Some(ran), Ok(_)) = (ran, &result) {
        *ran = true;
        return Verdict::Pass;
    }
    match result {
        Ok(v) => {
            if !accepts_value(expect) {
                return Verdict::Fail("expected error, got a value".into());
            }
            // the judge is not the case: its parse of the expected text and
            // its assertions' evaluation run outside the case's quota, the
            // ceiling and the deadline given back (cl plan-0474, decision
            // 763: a passing case was failed by its judge's own parse)
            let _ = d.meter.arm(crate::ctx::Quota::default());
            let ser = serialization_params(m);
            let j = Judging { serialization: Some(&ser), dynx: &d };
            match satisfies(&v, expect, &sc, &j) {
                Ok(true) => Verdict::Pass,
                // a serialization assertion's failure shows the serialization
                Ok(false) if describe(expect).contains("Serialization") => Verdict::Fail(format!(
                    "{} vs serialized {:?}",
                    describe(expect),
                    crate::serfn::serialize_declared(&v, &ser).map(|t| t.chars().take(400).collect::<String>()).unwrap_or_else(|e| format!("[{}]", e.code))
                )),
                Ok(false) => Verdict::Fail(format!("{} vs {}", describe(expect), joined(&v).unwrap_or_else(|e| e))),
                Err(JudgeError::NotYet(b, k)) => not_yet(&b, k),
                Err(JudgeError::Raised(e)) => judge_error(&e, &as_errors),
                Err(JudgeError::Text(t)) => Verdict::Fail(format!("judge: {t}")),
            }
        }
        Err(e) => judge_error(&e, &as_errors),
    }
}

/// The rows the kernel cannot finish in reasonable time, with why: each a
/// not-yet keyed by the limit, never run (one would hold the run for
/// hours).
pub const SLOW: &[(&str, &str)] = &[
    // 421,875 keys put and removed one at a time: the kernel's maps are
    // vectors, so each map:put or map:remove copies the map
    ("same-key-023", "a map of 421,875 entries updated per key (the kernel's maps copy)"),
    // 20,000 entries merged, then each key put and removed: three minutes
    ("same-key-025", "a map of 20,000 entries updated per key (the kernel's maps copy)"),
    // 28,125 keys of five types, each put and removed: a minute
    ("same-key-024", "a map of 28,125 entries updated per key (the kernel's maps copy)"),
];

/// The serialization parameters the prolog's output declarations set.
pub fn serialization_params(m: &Members) -> Vec<(String, String)> {
    m.setting("serialization-parameters")
        .and_then(Json::as_arr)
        .unwrap_or(&[])
        .iter()
        .filter_map(|p| match p.as_arr() {
            Some([Json::Str(k), Json::Str(v)]) => Some((k.clone(), v.clone())),
            _ => None,
        })
        .collect()
}

/// One row's outcome in a run.
#[derive(Clone, Debug)]
pub struct RowVerdict {
    pub name: String,
    pub set: String,
    pub bucket: &'static str,
    pub verdict: Verdict,
    /// The quota that refused the row, under a runner's quota per case
    /// (cl plan-0458).
    pub quota: Option<&'static str>,
}

/// Every row of CASES whose name contains ONLY (all when None), each in
/// exactly one of pass, fail, not yet; a panic is a FAIL naming it. Runs on
/// one thread with the parser's stack.
pub fn run_all(xs: &XqSuite, cases: &[Json], only: Option<&str>) -> Vec<RowVerdict> {
    crate::parse::on_stack(crate::parse::STACK, || {
                let mut out = Vec::with_capacity(cases.len());
                // the host's environment and clock (cl plan-0559)
                let trace = xdm::host::var("XQ_TRACE").is_some();
                let skip_list = xdm::host::var("XQ_SKIP").unwrap_or_default();
                let skip: Vec<&str> = skip_list.split(',').collect();
                for row in cases {
                    let name = row.get("name").and_then(Json::as_str).unwrap_or("?").to_string();
                    if only.is_some_and(|o| !name.contains(o)) {
                        continue;
                    }
                    let set = row.get("set").and_then(Json::as_str).unwrap_or("?").to_string();
                    let started = xdm::host::elapsed();
                    if let Some((_, why)) = SLOW.iter().find(|(n, _)| *n == name) {
                        out.push(RowVerdict { name, set, bucket: "xpath-only", verdict: not_yet("kernel limit", *why), quota: None });
                        continue;
                    }
                    if skip.iter().any(|s| *s == name) {
                        continue;
                    }
                    crate::ctx::take_case_trip();
                    let (verdict, bucket) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_row(xs, row))).unwrap_or_else(|p| {
                        let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                        (Verdict::Fail(format!("panic: {msg}")), "xpath-only")
                    });
                    if trace && xdm::host::elapsed().since(started).as_millis() > 200 {
                        eprintln!("slow {name}: {} ms", xdm::host::elapsed().since(started).as_millis());
                    }
                    out.push(RowVerdict { name, set, bucket, verdict, quota: crate::ctx::take_case_trip() });
                }
                out
            })
            .expect("the runner does not panic")
}

/// The buckets in the census's order (plan-0032 H2).
pub const BUCKETS: &[&str] = &["modules", "constructors", "prolog", "flwor", "control", "xpath-only"];

// ---------------------------------------------------------------------
// the module: its prolog and the library modules it imports

/// A declared variable, as the prolog writes it.
#[derive(Clone, Debug)]
pub struct VarDecl {
    /// The library namespace it was declared in ("" the main module).
    pub module: String,
    pub private: bool,
    pub name: String,
    pub ty: Option<Json>,
    pub value: Option<Json>,
    pub external: bool,
}

/// A declared function, as the prolog writes it.
#[derive(Clone, Debug)]
pub struct FnDecl {
    pub module: String,
    pub private: bool,
    pub uri: String,
    pub prefix: Option<String>,
    pub local: String,
    pub params: Vec<(String, Option<Json>)>,
    pub result: Option<Json>,
    pub body: Json,
    /// cl plan-0573: declared %updating (or with the bare keyword: XQUF 3.0
    /// §2.3.1)
    pub updating: bool,
}

/// The declarations of a main module and every library module it imports,
/// the libraries' first (each once).
#[derive(Clone, Debug, Default)]
pub struct Module {
    pub functions: Vec<FnDecl>,
    pub variables: Vec<VarDecl>,
    /// `declare context item`: its type, its value, whether external.
    pub context: Option<(Option<Json>, Option<Json>, bool)>,
    /// The library namespaces loaded.
    pub loaded: Vec<String>,
    /// The context item types the imported libraries declare: the query's
    /// context item must match each too (XQuery 3.1 §4.17: `the context
    /// item ... must match the declared type in every module').
    pub library_contexts: Vec<Json>,
}

type Refusal = Result<Verdict, XdmError>;

fn s_of(j: &Json, k: &str) -> Option<String> {
    j.get(k).and_then(Json::as_str).map(str::to_string)
}

/// PROLOG's declarations into MODULE. LIBRARY is the namespace a library
/// module's own declarations must be in (XQST0048).
fn declarations(prolog: &[Json], library: Option<&str>, module: &mut Module) -> Result<(), Refusal> {
    for d in prolog {
        match d.get("h").and_then(Json::as_str).unwrap_or("") {
            "function-decl" => {
                let uri = s_of(d, "uri").unwrap_or_default();
                let local = s_of(d, "local").unwrap_or_default();
                if let Some(lib) = library {
                    if uri != lib {
                        return Err(Err(XdmError::new("XQST0048", format!("the function {local} is not in the library's namespace"))));
                    }
                }
                let params: Vec<(String, Option<Json>)> = d
                    .get("params")
                    .and_then(Json::as_arr)
                    .unwrap_or(&[])
                    .iter()
                    .map(|p| (s_of(p, "name").unwrap_or_default(), p.get("type").cloned()))
                    .collect();
                if module.functions.iter().any(|f| f.uri == uri && f.local == local && f.params.len() == params.len()) {
                    return Err(Err(XdmError::new("XQST0034", format!("the function {local}#{} is declared twice", params.len()))));
                }
                let body = match d.get("body") {
                    Some(b) => b.clone(),
                    // an external function: none is available here
                    None => return Err(Err(XdmError::new("XPST0017", format!("the external function {local} is not available")))),
                };
                let private = d.get("private") == Some(&Json::Bool(true));
                let updating = d.get("annotations").and_then(Json::as_arr).unwrap_or(&[]).iter().any(|a| s_of(a, "uri").as_deref() == Some("http://www.w3.org/2012/xquery") && s_of(a, "local").as_deref() == Some("updating"));
                module.functions.push(FnDecl { module: library.unwrap_or("").to_string(), private, uri, prefix: s_of(d, "prefix"), local, params, result: d.get("return-type").cloned(), body, updating });
            }
            "var-decl" => {
                let name = s_of(d, "name").unwrap_or_default();
                if module.variables.iter().any(|v| v.name == name) {
                    return Err(Err(XdmError::new("XQST0049", format!("the variable ${name} is declared twice"))));
                }
                let external = d.get("external") == Some(&Json::Bool(true));
                let value = if external { d.get("default").cloned() } else { d.get("value").cloned() };
                let private = d.get("private") == Some(&Json::Bool(true));
                module.variables.push(VarDecl { module: library.unwrap_or("").to_string(), private, name, ty: d.get("type").cloned(), value, external });
            }
            "context-item-decl" if library.is_some() => {
                if let Some(t) = d.get("type") {
                    module.library_contexts.push(t.clone());
                }
            }
            "context-item-decl" => {
                module.context = Some((d.get("type").cloned(), d.get("value").cloned(), d.get("external") == Some(&Json::Bool(true))));
            }
            "import-module" => {}
            other => return Err(Ok(not_yet("prolog", other.to_string()))),
        }
    }
    Ok(())
}

/// The library modules PROLOG imports, read from their text (the export's
/// documents) under the binding XML11 and, V40, the 4.0 rules, into MODULE
/// before the importer's own declarations. Each import's files are looked
/// for as XQ::LIBRARY-MODULE-TRUENAMES looks: its location hints first, each
/// resolved against BASE — the query's static base for a main module, and
/// for a library the URI it was read from, its Static Base URI
/// (XQ::MODULE-LOCATION-HINT; spec:xquery-31#id-base-uri-decl “Base URI
/// Declaration”, XQuery 3.1 §4.5: `the Static Base URI property is used
/// when resolving relative references for module import', which with no
/// declaration `defaults … to the URI used to retrieve the entity') — a hint
/// that names no file passed over; then the location table. Until cl
/// plan-0360 the table alone was read, every hint passed over. Each caller
/// passes BASE through hint_base, so a module's `declare base-uri' comes
/// first (cl plan-0368).
fn imports(files: &dyn crate::ctx::DocSource, table: &[(String, String)], prolog: &[Json], xml11: bool, v40: bool, module: &mut Module, base: Option<&str>) -> Result<(), Refusal> {
    for d in prolog.iter().filter(|d| d.get("h").and_then(Json::as_str) == Some("import-module")) {
        let uri = s_of(d, "uri").unwrap_or_default();
        if module.loaded.contains(&uri) {
            continue;
        }
        module.loaded.push(uri.clone());
        let mut paths: Vec<String> = Vec::new();
        for hint in d.get("at").and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str) {
            let abs = match base {
                Some(b) if !crate::docs::has_scheme(hint) => xdm::rt::resolve_reference(hint, b),
                _ => hint.to_string(),
            };
            if let Some(path) = files.path_of(&abs).filter(|p| files.bytes(p).is_some()) {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
        for (_, f) in table.iter().filter(|(u, _)| *u == uri) {
            if !paths.contains(f) {
                paths.push(f.clone());
            }
        }
        if paths.is_empty() {
            return Err(Err(XdmError::new("XQST0059", format!("no module for {uri}"))));
        }
        for file in &paths {
            let Some(bytes) = files.bytes(file) else { return Err(Ok(not_yet("module", format!("{file} not in the export")))) };
            let text = String::from_utf8_lossy(bytes).to_string();
            // with its own settings: its `declare base-uri' governs its hints
            let members = crate::parse::parity::library_module_members_with_settings(&text, xml11, v40);
            let lib = match members.iter().find(|(k, _)| k == "module") {
                Some((_, Json::Obj(m))) => Members::of(m.clone()),
                _ => {
                    let code = members.iter().find(|(k, _)| k == "refused").and_then(|(_, v)| v.as_str()).unwrap_or("XQST0059").to_string();
                    return Err(Err(XdmError::new(if code.starts_with("untranslatable") { "XQST0059" } else { &code }, format!("the module {file} does not read"))));
                }
            };
            let lib_uri = lib.library.as_ref().and_then(|l| s_of(l, "uri"));
            if lib_uri.as_deref() != Some(uri.as_str()) {
                return Err(Err(XdmError::new("XQST0059", format!("{file} is not a library module for {uri}"))));
            }
            imports(files, table, &lib.prolog, xml11, v40, module, hint_base(&lib, Some(&files.uri_of(file))).as_deref())?;
            declarations(&lib.prolog, Some(&uri), module)?;
        }
    }
    Ok(())
}

/// XQ::MODULE-HINT-BASE: the base a module's relative location hints are
/// resolved against — its `declare base-uri' as written when absolute, or
/// made absolute against BASE, the base it is itself read under (a
/// library's file, a main module's query base); BASE when it declares
/// none. spec:xquery-31#id-base-uri-decl “Base URI Declaration” (XQuery
/// 3.1 §4.5): `the Static Base URI property is used when resolving
/// relative references for module import', and a relative declaration `is
/// made absolute by resolving it with respect to this same hierarchy' —
/// the encapsulating entity's base, then `the URI used to retrieve the
/// entity'. So a library's declared base wins over its file (cl plan-0363,
/// decision 602), and its file over nothing (cl plan-0360, 587). Until cl
/// plan-0368 no declaration was read for a hint here: a main module's were
/// resolved against the query's base before the prolog applied, a
/// library's against its file.
fn hint_base(m: &Members, base: Option<&str>) -> Option<String> {
    match m.setting("static-base-uri").and_then(Json::as_str) {
        Some(declared) if crate::docs::has_scheme(declared) => Some(declared.to_string()),
        Some(declared) => base.map(|b| xdm::rt::resolve_reference(declared, b)),
        None => base.map(str::to_string),
    }
}

/// The export's location table (a row's "modules"): (target namespace,
/// file) pairs.
pub fn module_table(row_modules: &[Json]) -> Vec<(String, String)> {
    row_modules.iter().filter_map(|m| Some((s_of(m, "uri")?, s_of(m, "file")?))).collect()
}

/// The main module's imports, read from FILES, their hints resolved against
/// its declared base made absolute against BASE, the query's static base,
/// or BASE (hint_base).
fn load_modules(files: &dyn crate::ctx::DocSource, xp40: bool, case: &Case, m: &Members, row_modules: &[Json], base: Option<&str>) -> Result<Module, Refusal> {
    let mut module = Module::default();
    imports(files, &module_table(row_modules), &m.prolog, case.v2.as_ref().is_some_and(|v| v.xml11()), xp40, &mut module, hint_base(m, base).as_deref())?;
    declarations(&m.prolog, None, &mut module)?;
    Ok(module)
}

/// The prolog's settings into the static and dynamic contexts.
fn apply_settings<'d>(m: &Members, module: &Module, d: &crate::ctx::Dyn<'d>, sc: &mut StaticContext) -> Result<(), Refusal> {
    let _ = module;
    // the prolog's namespace declarations: statically known, and what a
    // cast to xs:QName reads a prefix in
    for (p, u) in crate::xqeval::XQUERY_PREDECLARED {
        if !d.namespaces.borrow().iter().any(|(q, _)| q == p) {
            d.namespaces.borrow_mut().push((p.to_string(), u.to_string()));
        }
    }
    for (p, u) in &m.namespaces {
        sc.namespaces.push((p.clone(), u.clone()));
        d.namespaces.borrow_mut().push((p.clone(), u.clone()));
    }
    sc.default_element = d.namespaces.borrow().iter().rev().find(|(p, _)| p.is_empty()).map(|(_, u)| u.clone()).unwrap_or_default();
    for (k, v) in &m.settings {
        match k.as_str() {
            "default-element-namespace" => {
                let u = v.as_str().unwrap_or("").to_string();
                sc.default_element = u.clone();
                d.namespaces.borrow_mut().push((String::new(), u));
            }
            "static-base-uri" => {
                let u = v.as_str().unwrap_or("").to_string();
                let resolved = match d.base.borrow().as_deref() {
                    Some(b) if !crate::docs::has_scheme(&u) => xdm::rt::resolve_reference(&u, b),
                    _ => u,
                };
                *d.base.borrow_mut() = Some(resolved);
            }
            "default-collation" => {
                let u = v.as_str().unwrap_or("").to_string();
                if u == crate::funcs::CODEPOINT {
                    sc.default_collation = None;
                    *d.default_collation.borrow_mut() = None;
                } else if xdm::collation::parse_uri(&u).is_ok() {
                    sc.default_collation = Some(u.clone());
                    *d.default_collation.borrow_mut() = Some(u);
                } else {
                    return Err(Err(XdmError::new("XQST0038", format!("the default collation {u} is not supported"))));
                }
            }
            "default-order-empty" => sc.order_empty_greatest = v.as_str() == Some("greatest"),
            "copy-namespaces" => {
                let modes: Vec<&str> = v.as_arr().unwrap_or(&[]).iter().filter_map(Json::as_str).collect();
                sc.copy_namespaces = (modes.contains(&"preserve"), modes.contains(&"inherit"));
            }
            "decimal-formats" => {
                for f in v.as_arr().unwrap_or(&[]) {
                    let Some(parts) = f.as_arr() else { continue };
                    let name = parts.first().and_then(Json::as_str).map(str::to_string);
                    let props: Vec<(String, String)> = parts[1..]
                        .iter()
                        .filter_map(|p| match p.as_arr() {
                            Some([Json::Str(k), Json::Str(v)]) => Some((k.clone(), v.clone())),
                            _ => None,
                        })
                        .collect();
                    let mut dfs = d.decimal_formats.borrow_mut();
                    dfs.retain(|(n, _)| *n != name);
                    dfs.push((name, crate::fmtnum::DecimalFormat::with(&props)));
                }
            }
            "import-schemas" => return Err(Err(XdmError::new("XQST0059", "schema import: no schema is available"))),
            // cl plan-0573: XQuery 3.1 §4.6, the type annotation a
            // constructed element carries (XQuery 3.1 §3.9.1.1)
            "construction-mode" => sc.construction_strip = v.as_str() == Some("strip"),
            "serialization-parameters" => {}
            // cl plan-0573: XQUF 3.0 §4.1, the mode a list is made in
            "revalidation" => {
                sc.revalidation = match v.as_str() {
                    Some("strict") => "strict",
                    Some("lax") => "lax",
                    _ => "skip",
                }
            }
            other => return Err(Ok(not_yet("setting", other.to_string()))),
        }
    }
    Ok(())
}

/// A compiled module: its functions, its variables in order, its context
/// item declaration, its body.
pub struct Compiled {
    /// The imported libraries' context item types.
    pub library_contexts: Vec<SeqType>,
    pub functions: Arc<Vec<UserFn>>,
    pub variables: Vec<(String, Option<SeqType>, Option<Expr>, bool)>,
    pub context: Option<(Option<SeqType>, Option<Expr>, bool)>,
    pub body: Expr,
}

fn seq_type_of(j: &Option<Json>, sc: &StaticContext) -> Result<Option<SeqType>, CompileError> {
    match j {
        None => Ok(None),
        Some(j) => {
            let ir = Ir::decode(j).map_err(|e| CompileError::not_yet("decode", format!("{e:?}")))?;
            Ok(Some(crate::types::seq_type(&ir, sc)?))
        }
    }
}

fn ir_of(j: &Json) -> Result<Ir, CompileError> {
    Ir::decode(j).map_err(|e| match e {
        crate::ir::DecodeError::UnsupportedHead(h) => CompileError::not_yet("head", h),
        e => CompileError::not_yet("decode", format!("{e:?}")),
    })
}

fn compile_module(module: &Module, body: &Ir, sc: &mut StaticContext) -> Result<Compiled, CompileError> {
    sc.functions = module.functions.iter().map(|f| (f.uri.clone(), f.local.clone(), f.params.len())).collect();
    for v in &module.variables {
        if !sc.globals.contains(&v.name) {
            sc.globals.push(v.name.clone());
        }
    }
    // what code in the module M sees: every declaration but another
    // module's %private ones (XQuery 3.1 §4.18), which stay in the table
    // under a name no call can write, so the numbering holds
    // cl plan-0573: a call of a declared %updating function makes a body
    // updating (XQUF 3.0 §7.10)
    sc.updating_functions = module.functions.iter().filter(|f| f.updating).map(|f| (f.uri.clone(), f.local.clone(), f.params.len())).collect();
    let seen_from = |m: &str| -> StaticContext {
        let mut v = sc.clone();
        for (i, f) in module.functions.iter().enumerate() {
            if f.private && f.module != m {
                v.functions[i].1 = format!("\u{0}{}", f.local);
            }
        }
        v.globals.retain(|g| !module.variables.iter().any(|x| x.name == *g && x.private && x.module != m));
        v
    };
    let mut functions = Vec::with_capacity(module.functions.len());
    for f in &module.functions {
        let fsc = seen_from(&f.module);
        let sc = &fsc;
        let mut params = Vec::with_capacity(f.params.len());
        for (n, t) in &f.params {
            if params.iter().any(|(m, _): &(String, Option<SeqType>)| m == n) {
                return Err(CompileError::Static(XdmError::new("XQST0039", format!("the parameter ${n} appears twice"))));
            }
            params.push((n.clone(), seq_type_of(t, sc)?));
        }
        let result = seq_type_of(&f.result, sc)?;
        let mut inline = compile_function(sc, &params, result, &ir_of(&f.body)?)?;
        inline.updating = f.updating;
        functions.push(UserFn { uri: f.uri.clone(), prefix: f.prefix.clone(), local: f.local.clone(), f: Arc::new(inline) });
    }
    // a variable's value sees the variables declared before it (XPST0008
    // for a later one or itself); a function body sees them all
    let outer: Vec<String> = sc.globals.iter().filter(|g| !module.variables.iter().any(|v| v.name == **g)).cloned().collect();
    let mut variables = Vec::with_capacity(module.variables.len());
    for (i, v) in module.variables.iter().enumerate() {
        let mut vsc = seen_from(&v.module);
        // every other variable is in scope (XQuery 3.1 §4.16: a forward
        // reference is allowed, a cycle XQDY0054); itself is not (XPST0008)
        let _ = i;
        vsc.globals = outer.iter().cloned().chain(module.variables.iter().filter(|w| w.name != v.name && (!w.private || w.module == v.module)).map(|v| v.name.clone())).collect();
        let value = match &v.value {
            Some(j) => Some(compile_expr(&vsc, &ir_of(j)?)?),
            None => None,
        };
        variables.push((v.name.clone(), seq_type_of(&v.ty, sc)?, value, v.external));
    }
    let context = match &module.context {
        None => None,
        Some((t, v, ext)) => Some((
            seq_type_of(t, sc)?,
            match v {
                Some(j) => Some(compile_expr(sc, &ir_of(j)?)?),
                None => None,
            },
            *ext,
        )),
    };
    let body = compile_expr(&seen_from(""), body)?;
    let library_contexts = module.library_contexts.iter().map(|t| seq_type_of(&Some(t.clone()), sc).map(Option::unwrap)).collect::<Result<_, _>>()?;
    Ok(Compiled { library_contexts, functions: Arc::new(functions), variables, context, body })
}

fn check<'d>(v: Seq<'d>, t: &Option<SeqType>, d: &crate::ctx::Dyn<'d>, what: &str) -> XdmResult<Seq<'d>> {
    match t {
        Some(t) if !t.matches_in(&v, Some(d)) => Err(XdmError::new("XPTY0004", format!("{what} does not match its declared type"))),
        _ => Ok(v),
    }
}

/// The module evaluated: the context item (the environment's, else the
/// declaration's), the variables in order, the body.
fn run_compiled<'d>(c: &Compiled, context: Option<Item<'d>>, d: &crate::ctx::Dyn<'d>) -> XdmResult<Seq<'d>> {
    let context = prepare(c, context, d)?;
    let frame = Frame::new(d);
    let focus = match &context {
        Some(i) => Focus { item: Some(i.clone()), position: 1, size: 1 },
        None => Focus::absent(),
    };
    c.body.eval(&Cx::new(focus, &frame))
}

/// The module's prolog evaluated into D: its functions, the context item
/// (the environment's, else the declaration's), its variables in order;
/// the context item answered.
fn prepare<'d>(c: &Compiled, context: Option<Item<'d>>, d: &crate::ctx::Dyn<'d>) -> XdmResult<Option<Item<'d>>> {
    *d.user.borrow_mut() = Arc::clone(&c.functions);
    let frame = Frame::new(d);
    let mut context = context;
    for (name, t, value, external) in &c.variables {
        if *external && d.globals.borrow().contains_key(name) {
            let v = d.globals.borrow()[name].clone();
            check(v, t, d, &format!("the external variable ${name}"))?;
            continue;
        }
        if let Some(e) = value {
            d.pending.borrow_mut().insert(name.clone(), Arc::new((e.clone(), t.clone())));
        }
    }
    // the context item declaration (its value may read the variables)
    if let Some((t, value, external)) = &c.context {
        if context.is_none() || !*external {
            if let Some(v) = value {
                let cx = Cx::new(Focus::absent(), &frame);
                let v = v.eval(&cx)?;
                match v.as_slice() {
                    [one] => context = Some(one.clone()),
                    _ => return Err(XdmError::new("XPTY0004", "the context item's value is not one item")),
                }
            }
        }
        if let (Some(t), Some(i)) = (t, &context) {
            if !t.matches_in(std::slice::from_ref(i), Some(d)) {
                return Err(XdmError::new("XPTY0004", "the context item does not match its declared type"));
            }
        }
    }
    if let Some(i) = &context {
        if c.library_contexts.iter().any(|t| !t.matches_in(std::slice::from_ref(i), Some(d))) {
            return Err(XdmError::new("XPTY0004", "the context item does not match an imported module's declared type"));
        }
    }
    *d.context_item.borrow_mut() = context.clone();
    // each in order, as declared: a value read before its turn is computed
    // then
    for (name, _, _, _) in &c.variables {
        d.global(name)?;
    }
    Ok(context)
}

/// A node written as XML, simply (a pin's rendering, not a serializer's):
/// names lexical, attributes in order, text and attribute values escaped.
pub fn render(n: xdm::NodeRef<'_>) -> String {
    use xdm::NodeKind as K;
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    match n.kind() {
        K::Document => n.children().map(render).collect(),
        K::Element => {
            let name = n.name().map(|q| q.lexical()).unwrap_or_default();
            let mut s = format!("<{name}");
            for (p, u) in n.namespace_declarations() {
                if p.is_empty() {
                    s.push_str(&format!(" xmlns=\"{u}\""));
                } else {
                    s.push_str(&format!(" xmlns:{p}=\"{u}\""));
                }
            }
            for a in n.attributes() {
                s.push_str(&format!(" {}=\"{}\"", a.name().map(|q| q.lexical()).unwrap_or_default(), esc(a.value().unwrap_or("")).replace('"', "&quot;")));
            }
            let kids: String = n.children().map(render).collect();
            if kids.is_empty() {
                s.push_str("/>");
            } else {
                s.push_str(&format!(">{kids}</{name}>"));
            }
            s
        }
        K::Text => esc(n.value().unwrap_or("")),
        K::Comment => format!("<!--{}-->", n.value().unwrap_or("")),
        K::ProcessingInstruction => format!("<?{} {}?>", n.name().map(|q| q.lexical()).unwrap_or_default(), n.value().unwrap_or("")),
        K::Attribute => format!("{}=\"{}\"", n.name().map(|q| q.lexical()).unwrap_or_default(), n.value().unwrap_or("")),
        K::Namespace => format!("xmlns:{}=\"{}\"", n.name().map(|q| q.local.to_string()).unwrap_or_default(), n.value().unwrap_or("")),
    }
}

/// A main module's TEXT evaluated with no environment (the pins'
/// entry): its items rendered and joined by a space, or the error's code.
pub fn evaluate_text(text: &str) -> Result<String, String> {
    evaluate_text_with(text, &[])
}

/// TEXT evaluated with library MODULES the case declares: (target
/// namespace, path, text) each, as a QT3 case's <module uri file> (the
/// pins of fn:load-xquery-module, plan-0034 S1).
pub fn evaluate_text_with(text: &str, modules: &[(&str, &str, &str)]) -> Result<String, String> {
    evaluate_text_as(text, modules, false, false, false, None)
}

/// TEXT's result serialized as its output declarations ask (a debugging
/// aid for the serialization rows, examples/xq.rs --ser).
pub fn serialize_text(text: &str) -> Result<String, String> {
    evaluate_text_as(text, &[], true, false, false, None)
}

/// TEXT evaluated in a 4.0 static context (plan-0099 S3: F&O 4.0's
/// functions and declared signatures, 4.0's coercions), as a QT4 case is;
/// the text is still read by this port's XQuery 3.1 grammar (a debugging
/// aid and the 4.0 pins; examples/xq.rs --40).
pub fn evaluate_text_40(text: &str) -> Result<String, String> {
    evaluate_text_as(text, &[], false, true, false, None)
}

/// TEXT evaluated as [`evaluate_text`] (3.1) or [`evaluate_text_40`] (XP40),
/// a dynamic error answered `CODE message' rather than its code alone: where
/// an error is raised, when two places raise the same code (plan-0114 S1,
/// fn:replace's door and its body; examples/xq.rs --msg).
pub fn evaluate_text_message(text: &str, xp40: bool) -> Result<String, String> {
    evaluate_text_as(text, &[], false, xp40, true, None)
}

/// [`evaluate_text_message`] with EXPath Binary 4.0 in the static context,
/// as a QT4 case has it (cl plan-0353 G2's cells).
pub fn evaluate_text_message_with_binary(text: &str, xp40: bool) -> Result<String, String> {
    BINARY.with(|b| b.set(true));
    let r = evaluate_text_as(text, &[], false, xp40, true, None);
    BINARY.with(|b| b.set(false));
    r
}

/// [`evaluate_text_message`] held to QUOTA (cl plan-0445: the cells of a
/// try/catch around a quota, which XPath's host grammar does not read).
pub fn evaluate_text_message_limited(text: &str, xp40: bool, quota: crate::ctx::Quota) -> Result<String, String> {
    QUOTA.with(|q| q.set(quota));
    let r = evaluate_text_as(text, &[], false, xp40, true, None);
    QUOTA.with(|q| q.set(crate::ctx::Quota::default()));
    r
}

/// [`evaluate_text_message_limited`] with EXPath Binary 4.0 in the static
/// context (cl plan-0469: the cells of bin:pad-left and its kin under a
/// quota).
pub fn evaluate_text_message_limited_with_binary(text: &str, xp40: bool, quota: crate::ctx::Quota) -> Result<String, String> {
    BINARY.with(|b| b.set(true));
    let r = evaluate_text_message_limited(text, xp40, quota);
    BINARY.with(|b| b.set(false));
    r
}

thread_local! {
    /// [`evaluate_text_message_with_binary`]'s switch, read where the text's
    /// static context is made.
    static BINARY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// [`evaluate_text_message_limited`]'s quota, armed where the text's
    /// dynamic context is made.
    static QUOTA: std::cell::Cell<crate::ctx::Quota> = std::cell::Cell::new(crate::ctx::Quota::default());
}

/// [`evaluate_text_message`] with the value handed to FINISH in the
/// evaluation's own lifetime, its answer the text (plan-0134 S1: the
/// compiled tier's cells, an array's members given to a kernel entry as
/// the emitted code gives it its arguments).
pub fn evaluate_text_then(text: &str, xp40: bool, finish: &(dyn for<'d> Fn(&[Item<'d>]) -> String + Sync)) -> Result<String, String> {
    evaluate_text_as(text, &[], false, xp40, true, Some(finish))
}

/// [`evaluate_text_message`] with library MODULES as [`evaluate_text_with`]
/// takes them (plan-0116 S1: cl plan-0112's load-xquery-module cells;
/// examples/xq.rs --module).
pub fn evaluate_text_message_with(text: &str, modules: &[(&str, &str, &str)], xp40: bool) -> Result<String, String> {
    evaluate_text_as(text, modules, false, xp40, true, None)
}

/// A main module's TEXT run as a host runs one (cl plan-0655: the `weft'
/// command, crates/xml): its static base URI BASE; the context item, when
/// CONTEXT is given, the document node of that text parsed at that URI;
/// fn:doc, fn:unparsed-text and the module imports read through DOCS. The
/// result serialized as the module's output declarations ask (XQuery 3.1
/// §2.2.4; XQuery 3.1 Appendix C.1's defaults where it declares none), or the
/// error answered `CODE message'. The query is read and run under 3.1, or
/// under 4.0 when it declares `xquery version "4.0"', as
/// [`evaluate_text_message`] reads one.
pub fn run_main_module(text: &str, base: &str, context: Option<(&str, &str)>, docs: &(dyn crate::ctx::DocSource + Sync)) -> Result<String, String> {
    run_main_module_limited(text, base, context, docs, crate::ctx::Quota::default())
}

/// [`run_main_module`] held to QUOTA from when the query has been read (cl
/// plan-0725).
pub fn run_main_module_limited(text: &str, base: &str, context: Option<(&str, &str)>, docs: &(dyn crate::ctx::DocSource + Sync), quota: crate::ctx::Quota) -> Result<String, String> {
    let text = text.to_string();
    let base = base.to_string();
    let context = context.map(|(t, u)| (t.to_string(), u.to_string()));
    let message = |e: XdmError| format!("{} {}", e.code, e.message);
    crate::parse::on_stack(crate::parse::STACK, move || {
        let opts = crate::parse::ReadOptions { mode: crate::parse::peg::Mode::XQuery, xml11: false, v40: false, update: false };
        let (ir, bindings) = crate::parse::read_here(&text, opts).map_err(|e| format!("{} {}", e.code, e.message))?;
        let mut ns: Vec<(String, String)> = bindings.clone();
        ns.extend(crate::parse::write::XQUERY_PREDECLARED.iter().chain(crate::parse::write::IMPLICIT_NAMESPACES).map(|(p, u)| (p.to_string(), u.to_string())));
        let st = crate::parse::write::Statics { namespaces: ns, default_element_namespace: String::new() };
        let written = st.module_json(&ir).map_err(|u| format!("untranslatable {}", u.0))?;
        let mut members = Vec::new();
        if !bindings.is_empty() {
            members.push(("namespaces".to_string(), Json::Arr(bindings.iter().map(|(p, u)| Json::Arr(vec![Json::Str(p.clone()), Json::Str(u.clone())])).collect())));
        }
        members.extend(written.members);
        members.push(("ir".into(), written.body.unwrap_or(Json::Null)));
        let m = Members::of(members);
        let xp40 = m.run_40(false);
        let body = Ir::decode(m.body.as_ref().ok_or("no body")?).map_err(|e| format!("{e:?}"))?;
        let case = Case { name: String::new(), set: String::new(), expr: String::new(), ir: None, expect: None, v2: None };
        let refused = |r: Refusal| match r {
            Ok(v) => format!("{v:?}"),
            Err(e) => format!("{} {}", e.code, e.message),
        };
        let module = load_modules(docs, xp40, &case, &m, &[], Some(&base)).map_err(refused)?;
        let arena = TreeArena::new();
        let mut d = crate::ctx::Dyn::empty();
        d.arena = Some(&arena);
        d.docs = Some(docs);
        d.meter.arm(quota).map_err(|m| format!("{} {m}", crate::ctx::QUOTA_CODE))?;
        *d.base.borrow_mut() = Some(base.clone());
        d.xp40.set(xp40);
        let mut sc = StaticContext { xquery: true, xp40, ..StaticContext::default() };
        apply_settings(&m, &module, &d, &mut sc).map_err(refused)?;
        let c = compile_module(&module, &body, &mut sc).map_err(|e| match e {
            CompileError::Static(e) => message(e),
            CompileError::NotYet { bucket, key } => format!("not yet: {bucket}: {key}"),
        })?;
        let item = match &context {
            None => None,
            Some((t, u)) => Some(Item::Node(arena.alloc(xdm::Document::parse_at(t, u).map_err(message)?).root_ref())),
        };
        rt::current_datetime_reset();
        let v = run_compiled(&c, item, &d).map_err(message)?;
        // XQuery 3.1 Appendix C.1: omit-xml-declaration's default is yes
        let mut pairs = serialization_params(&m);
        if !pairs.iter().any(|(k, _)| k == "omit-xml-declaration") {
            pairs.insert(0, ("omit-xml-declaration".to_string(), "yes".to_string()));
        }
        crate::serfn::serialize_declared(&v, &pairs).map_err(message)
    })
    .unwrap_or_else(|_| Err("the evaluator panicked".to_string()))
}

/// The static base URI of a query evaluate_text_as reads, its files under
/// file:///pins/.
const PINS_QUERY: &str = "file:///pins/query.xq";

fn evaluate_text_as(text: &str, modules: &[(&str, &str, &str)], serialize: bool, xp40: bool, message: bool, finish: Option<&(dyn for<'d> Fn(&[Item<'d>]) -> String + Sync)>) -> Result<String, String> {
    let text = text.to_string();
    // read on the caller's thread, before the parser's thread is made
    let binary = BINARY.with(|b| b.get());
    let quota = QUOTA.with(|q| q.get());
    let mut suite = Suite { virtual_root: "file:///pins/".into(), ..Suite::default() };
    for (_, path, t) in modules {
        suite.files.insert(path.to_string(), t.as_bytes().to_vec());
    }
    let table: Vec<(String, String)> = modules.iter().map(|(u, p, _)| (u.to_string(), p.to_string())).collect();
    let suite = &suite;
    crate::parse::on_stack(crate::parse::STACK, move || {
                let opts = crate::parse::ReadOptions { mode: crate::parse::peg::Mode::XQuery, xml11: false, v40: xp40, update: false };
                let (ir, bindings) = crate::parse::read_here(&text, opts).map_err(|e| e.code)?;
                let mut ns: Vec<(String, String)> = bindings.clone();
                ns.extend(crate::parse::write::XQUERY_PREDECLARED.iter().chain(crate::parse::write::IMPLICIT_NAMESPACES).map(|(p, u)| (p.to_string(), u.to_string())));
                let st = crate::parse::write::Statics { namespaces: ns, default_element_namespace: String::new() };
                let written = st.module_json(&ir).map_err(|u| format!("untranslatable {}", u.0))?;
                let mut members = Vec::new();
                if !bindings.is_empty() {
                    members.push(("namespaces".to_string(), Json::Arr(bindings.iter().map(|(p, u)| Json::Arr(vec![Json::Str(p.clone()), Json::Str(u.clone())])).collect())));
                }
                members.extend(written.members);
                members.push(("ir".into(), written.body.unwrap_or(Json::Null)));
                let m = Members::of(members);
                // the run's generation: the host's, or 4.0 where the module
                // declares it
                let xp40 = m.run_40(xp40);
                let body = Ir::decode(m.body.as_ref().ok_or("no body")?).map_err(|e| format!("{e:?}"))?;
                // the files it was handed, a main module's hints resolved
                // against its own base (until cl plan-0360 an empty suite:
                // every `import module' here was XQST0059)
                let module = load_modules(suite, xp40, &Case { name: String::new(), set: String::new(), expr: String::new(), ir: None, expect: None, v2: None }, &m, &[], Some(PINS_QUERY)).map_err(|r| match r {
                    Ok(v) => format!("{v:?}"),
                    Err(e) => e.code,
                })?;
                let arena = TreeArena::new();
                let mut d = crate::ctx::Dyn::empty();
                d.arena = Some(&arena);
                d.docs = Some(suite);
                *d.module_table.borrow_mut() = table;
                *d.base.borrow_mut() = Some(PINS_QUERY.into());
                d.xp40.set(xp40);
                d.meter.arm(quota)?;
                let mut sc = StaticContext { xquery: true, xp40, expath_binary: binary, ..StaticContext::default() };
                apply_settings(&m, &module, &d, &mut sc).map_err(|r| match r {
                    Ok(v) => format!("{v:?}"),
                    Err(e) => e.code,
                })?;
                let c = compile_module(&module, &body, &mut sc).map_err(|e| match e {
                    CompileError::Static(e) => e.code,
                    CompileError::NotYet { bucket, key } => format!("not yet: {bucket}: {key}"),
                })?;
                let v = run_compiled(&c, None, &d).map_err(|e| if message { format!("{} {}", e.code, e.message) } else { e.code })?;
                if serialize {
                    return crate::serfn::serialize_declared(&v, &serialization_params(&m)).map_err(|e| format!("{} {}", e.code, e.message));
                }
                if let Some(f) = finish {
                    return Ok(f(&v));
                }
                Ok(v.iter()
                    .map(|i| match i {
                        Item::Node(n) => render(*n),
                        Item::Atomic(a) => a.string_value(),
                        other => format!("{other:?}"),
                    })
                    .collect::<Vec<_>>()
                    .join(" "))
            })
            .expect("no panic")
}

/// cl plan-0517: [`crate::update::XQueryUpdate`]'s read and evaluation, on
/// the parser's stack: TEXT read, its category checked (XQUF 3.0's rules)
/// and compiled with EXTERNALS declared; unless CHECK_ONLY, evaluated over
/// DOCUMENTS (each a Document built from its live tree), the context item
/// DOCUMENTS[CONTEXT], VARIABLES bound as xs:strings — its pending update
/// list, every base one of DOCUMENTS (else refused by name), nothing edited.
pub(crate) fn run_update(text: &str, externals: &[String], documents: &[crate::update::LiveDocument], context: Option<usize>, variables: &[(String, String)], check_only: bool) -> XdmResult<Option<crate::pul::Pul>> {
    let refused = |e: crate::parse::actions::ReadError| {
        if e.code == crate::parse::actions::XQUF_EVAL || e.code == "unsupported" {
            crate::plan::not_yet_error(&e.code, e.message)
        } else {
            XdmError::new(&e.code, e.message)
        }
    };
    // the facility on: a host's update is read as CL reads one (cl plan-0603)
    let opts = crate::parse::ReadOptions { mode: crate::parse::peg::Mode::XQuery, xml11: false, v40: false, update: true };
    let (ir, bindings) = crate::parse::read_here(text, opts).map_err(refused)?;
    let updating = crate::parse::categories::category_in(&ir, &bindings).map_err(refused)?;
    let mut ns: Vec<(String, String)> = bindings.clone();
    ns.extend(crate::parse::write::XQUERY_PREDECLARED.iter().chain(crate::parse::write::IMPLICIT_NAMESPACES).map(|(p, u)| (p.to_string(), u.to_string())));
    let st = crate::parse::write::Statics { namespaces: ns, default_element_namespace: String::new() };
    let written = st.module_json(&ir).map_err(|u| crate::plan::not_yet_error("untranslatable", u.0))?;
    let mut members = Vec::new();
    if !bindings.is_empty() {
        members.push(("namespaces".to_string(), Json::Arr(bindings.iter().map(|(p, u)| Json::Arr(vec![Json::Str(p.clone()), Json::Str(u.clone())])).collect())));
    }
    members.extend(written.members);
    members.push(("ir".into(), written.body.unwrap_or(Json::Null)));
    let m = Members::of(members);
    let body = Ir::decode(m.body.as_ref().ok_or_else(|| crate::plan::not_yet_error("module", "no body"))?).map_err(|e| crate::plan::not_yet_error("decode", format!("{e:?}")))?;
    let suite = Suite { virtual_root: "file:///live/".into(), ..Suite::default() };
    let case = Case { name: String::new(), set: String::new(), expr: String::new(), ir: None, expect: None, v2: None };
    let as_error = |r: Refusal| match r {
        Ok(v) => crate::plan::not_yet_error("module", format!("{v:?}")),
        Err(e) => e,
    };
    let module = load_modules(&suite, false, &case, &m, &[], None).map_err(as_error)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&suite);
    let mut sc = StaticContext { xquery: true, ..StaticContext::default() };
    apply_settings(&m, &module, &d, &mut sc).map_err(as_error)?;
    for name in externals {
        sc.globals.push(name.clone());
    }
    let compiled = compile_module(&module, &body, &mut sc).map_err(|e| match e {
        CompileError::Static(e) => e,
        CompileError::NotYet { bucket, key } => crate::plan::not_yet_error(bucket, key),
    })?;
    if check_only {
        return Ok(None);
    }
    let mut live = Vec::new();
    for doc in documents {
        let built = arena.alloc(crate::update::document_of(&doc.tree, &doc.uri)?);
        d.loaded.borrow_mut().insert(doc.uri.clone(), built);
        live.push(Some(built));
    }
    for (name, value) in variables {
        d.globals.borrow_mut().insert(name.clone(), vec![Item::Atomic(xdm::AtomicValue::string(value))]);
    }
    let context = match context {
        Some(i) => Some(Item::Node(live.get(i).copied().flatten().ok_or_else(|| crate::plan::not_yet_error("xquf-api", format!("no live document {i}")))?.root_ref())),
        None => None,
    };
    // the facility is on for every query the API reads (cl plan-0573: a
    // dynamic call of an updating function is XUDY0038 in a simple one
    // too, and an updating one's list is in force)
    let _ = updating;
    *d.updates.borrow_mut() = Some(Vec::new());
    run_compiled(&compiled, context, &d)?;
    let pending = d.updates.borrow_mut().take().unwrap_or_default();
    let trees: Vec<Option<crate::pul::XNode>> = documents.iter().map(|doc| Some(doc.tree.clone())).collect();
    let (list, _) = crate::update::list_of(&pending, &live, &trees, sc.copy_namespaces.1, sc.revalidation, &crate::update::text_digest);
    if let Some(b) = list.bases.iter().find(|b| b.source.is_none()) {
        return Err(crate::plan::not_yet_error(crate::update::TARGET_NOT_LIVE, format!("base {} (a {}) is in no live document the host handed", b.id, b.kind)));
    }
    Ok(Some(list))
}

// ---------------------------------------------------------------------
// fn:load-xquery-module (plan-0034 S1)

/// A refusal as an error the function raises: a not-yet keeps its key; an
/// error reading or compiling the library is FOQM0003 (F&O 3.1 §16.3.1:
/// `If a static error (including a statically-detected type error) is
/// encountered when processing the library module, a dynamic error is
/// raised').
fn as_static(r: Refusal) -> XdmError {
    match r {
        Ok(Verdict::NotYet { bucket, key }) => crate::plan::not_yet_error(&bucket, key),
        Ok(v) => crate::plan::not_yet_error("module", format!("{v:?}")),
        Err(e) if e.code == crate::plan::NOT_YET => e,
        Err(e) => XdmError::new("FOQM0003", format!("the library module: {} {}", e.code, e.message)),
    }
}

/// The options map, as F&O 3.1 §16.3.1's table types it under the option
/// parameter conventions (F&O 3.1 §1.5): xquery-version xs:decimal,
/// location-hints xs:string*, context-item item()?, variables and
/// vendor-options map(xs:QName, item()*); a value that does not convert
/// is XPTY0004; an option the table does not name is ignored. Answers the
/// hints, the context item, the variables.
#[allow(clippy::type_complexity)]
fn module_options<'d>(options: Option<&[Item<'d>]>, d: &Dyn<'d>) -> XdmResult<(Vec<String>, Option<Item<'d>>, Vec<(xdm::QName, Seq<'d>)>)> {
    use crate::options::{atomic, item_opt, map_of, Options};
    use crate::types::Occ;
    const TABLE: &[(&str, fn() -> SeqType)] = &[
        ("xquery-version", || atomic("decimal", Occ::One)),
        ("location-hints", || atomic("string", Occ::Star)),
        ("context-item", item_opt),
        ("variables", || map_of("QName")),
        ("vendor-options", || map_of("QName")),
    ];
    let o = Options::of("fn:load-xquery-module", options, TABLE)?;
    // xquery-version first: a version no processor here supports is
    // FOQM0006 (`No XQuery processor supporting the requested version of
    // XQuery is available'), asked before the module is looked for
    if let Some(v) = o.get("xquery-version", d)? {
        let n = match v.as_slice() {
            [Item::Atomic(a)] => a.string_value().trim().parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        };
        if n > 3.1 {
            return Err(XdmError::new("FOQM0006", format!("fn:load-xquery-module: no XQuery {n} processor is available")));
        }
    }
    let hints = o.get("location-hints", d)?.unwrap_or_default().iter().map(|i| match i {
        Item::Atomic(a) => a.string_value(),
        _ => String::new(),
    }).collect();
    let context = o.get("context-item", d)?.and_then(|v| v.into_iter().next());
    let qname_map = |k: &str| -> XdmResult<Vec<(xdm::QName, Seq<'d>)>> {
        match o.get(k, d)?.as_deref() {
            Some([Item::Map(vm)]) => Ok(vm
                .entries
                .iter()
                .filter_map(|(key, v)| match key {
                    xdm::AtomicValue::QName(q) => Some((q.clone(), v.clone())),
                    _ => None,
                })
                .collect()),
            _ => Ok(Vec::new()),
        }
    };
    let variables = qname_map("variables")?;
    qname_map("vendor-options")?;
    Ok((hints, context, variables))
}

/// The library module for URI: (its corpus path, its members), the first
/// found at the location HINTS (resolved against the static base), then in
/// the case's module table; FOQM0002 when none is a library module for
/// URI; FOQM0003 for one that does not read.
fn find_library(uri: &str, hints: &[String], d: &Dyn<'_>) -> XdmResult<(String, Members)> {
    let docs = d.docs.ok_or_else(|| XdmError::new("FOQM0002", format!("no library module for {uri}")))?;
    let base = d.base.borrow().clone();
    let mut paths: Vec<String> = hints
        .iter()
        .filter_map(|h| {
            let abs = match &base {
                Some(b) if !crate::docs::has_scheme(h) => xdm::rt::resolve_reference(h, b),
                _ => h.clone(),
            };
            docs.path_of(&abs)
        })
        .collect();
    paths.extend(d.module_table.borrow().iter().filter(|(u, _)| u == uri).map(|(_, f)| f.clone()));
    let xml11 = d.xml11.get();
    // the generation in force reads the library: under 4.0 its raw C0 and
    // C1 controls are XPST0003 (cl plan-0338, decision 541)
    let v40 = d.xp40.get();
    let mut seen = Vec::new();
    for path in paths {
        if seen.contains(&path) {
            continue;
        }
        seen.push(path.clone());
        let Some(bytes) = docs.bytes(&path) else { continue };
        let text = String::from_utf8_lossy(bytes).to_string();
        // the parser wants its own stack (a library is read mid-evaluation)
        let members = crate::parse::on_stack(crate::parse::STACK, || crate::parse::parity::library_module_members_with_settings(&text, xml11, v40))
        .map_err(|_| XdmError::new("FOQM0003", format!("the library module {path} does not read")))?;
        let lib = match members.iter().find(|(k, _)| k == "module") {
            Some((_, Json::Obj(m))) => Members::of(m.clone()),
            _ => {
                let code = members.iter().find(|(k, _)| k == "refused").and_then(|(_, v)| v.as_str()).unwrap_or("XPST0003").to_string();
                if code.starts_with("untranslatable") {
                    return Err(crate::plan::not_yet_error("module", format!("{path}: {code}")));
                }
                return Err(XdmError::new("FOQM0003", format!("the library module {path} does not read: {code}")));
            }
        };
        if lib.library.as_ref().and_then(|l| s_of(l, "uri")).as_deref() == Some(uri) {
            return Ok((path, lib));
        }
    }
    Err(XdmError::new("FOQM0002", format!("no library module for {uri}")))
}

/// fn:load-xquery-module (F&O 3.1 §16.3.1): the library module for
/// MODULE_URI loaded — read from its text, compiled with its own
/// settings, its variables evaluated in a context of its own (the
/// options' context item and external variables, FOQM0005 for a value
/// its declared type does not take, without conversion) — answered as a
/// map: "variables" (each public variable it declares, by name) and
/// "functions" (each public function it declares, by name, then arity, as
/// a function item that runs in the module's context). A transitively
/// imported module's declarations are not in the result, but the
/// options' variables reach its externals.
pub fn load_xquery_module<'d>(module_uri: &[Item<'d>], options: Option<&[Item<'d>]>, d: &Dyn<'d>) -> XdmResult<Seq<'d>> {
    let uri = match crate::funcs::atomize(module_uri.to_vec())?.as_slice() {
        [Item::Atomic(a @ (xdm::AtomicValue::String(..) | xdm::AtomicValue::UntypedAtomic(_) | xdm::AtomicValue::AnyUri(_)))] => a.string_value(),
        _ => return Err(XdmError::new("XPTY0004", "fn:load-xquery-module: the module URI is not one xs:string")),
    };
    if uri.is_empty() {
        return Err(XdmError::new("FOQM0001", "fn:load-xquery-module: the module URI is empty"));
    }
    let (hints, context, supplied) = module_options(options, d)?;
    let (path, lib) = find_library(&uri, &hints, d)?;
    // its declarations and those of what it imports (itself not again)
    let mut module = Module { loaded: vec![uri.clone()], ..Module::default() };
    let table = d.module_table.borrow().clone();
    let docs = d.docs.expect("find_library found a document source");
    imports(docs, &table, &lib.prolog, d.xml11.get(), d.xp40.get(), &mut module, hint_base(&lib, Some(&docs.uri_of(&path))).as_deref()).map_err(as_static)?;
    let imported = module.library_contexts.len();
    declarations(&lib.prolog, Some(&uri), &mut module).map_err(as_static)?;
    // its own context item declaration is the module's, not an import's
    module.library_contexts.truncate(imported);
    if let Some(c) = lib.prolog.iter().find(|d| d.get("h").and_then(Json::as_str) == Some("context-item-decl")) {
        module.context = Some((c.get("type").cloned(), c.get("value").cloned(), c.get("external") == Some(&Json::Bool(true))));
    }
    // a context of its own: the state's slot first, so a closure its code
    // makes names it
    let state = {
        let mut states = d.package_states.borrow_mut();
        states.push(Rc::new(crate::ctx::PackageState::default()));
        states.len() - 1
    };
    let fresh = crate::ctx::PackageState::default();
    *fresh.base.borrow_mut() = Some(docs.uri_of(&path));
    fresh.swap(d);
    let was = d.active_package.replace(Some(state));
    let r = load_into(&uri, &lib, &module, context, &supplied, state, d);
    d.package_states.borrow_mut()[state] = Rc::new(crate::ctx::PackageState::snapshot(d));
    fresh.swap(d);
    d.active_package.set(was);
    r
}

/// The loaded module's prolog evaluated in D (its state swapped in) and
/// the result map built.
fn load_into<'d>(uri: &str, lib: &Members, module: &Module, context: Option<Item<'d>>, supplied: &[(xdm::QName, Seq<'d>)], state: usize, d: &Dyn<'d>) -> XdmResult<Seq<'d>> {
    // its own prolog's namespaces: its module prefix among them, as a
    // lexical QName its code resolves at run time sees them
    if let Some(l) = &lib.library {
        if let (Some(p), Some(u)) = (s_of(l, "prefix"), s_of(l, "uri")) {
            d.namespaces.borrow_mut().push((p, u));
        }
    }
    let mut sc = StaticContext { xquery: true, ..StaticContext::default() };
    apply_settings(lib, module, d, &mut sc).map_err(as_static)?;
    let empty = Ir::decode(&Json::Obj(vec![("h".into(), Json::Str("sequence".into())), ("a".into(), Json::Arr(Vec::new()))])).map_err(|e| crate::plan::not_yet_error("decode", format!("{e:?}")))?;
    let compiled = match compile_module(module, &empty, &mut sc) {
        Ok(c) => c,
        Err(CompileError::NotYet { bucket, key }) => return Err(crate::plan::not_yet_error(&bucket, key)),
        Err(CompileError::Static(e)) => return Err(as_static(Err(e))),
    };
    // the supplied externals, of ANY module it reaches: each must match
    // the declared type without conversion (FOQM0005)
    for (q, v) in supplied {
        let name = format!("Q{{{}}}{}", q.namespace.as_deref().unwrap_or(""), q.local);
        let Some((_, t, _, true)) = compiled.variables.iter().find(|(n, ..)| *n == name) else { continue };
        if let Some(t) = t {
            if !t.matches_in(v, Some(d)) {
                return Err(XdmError::new("FOQM0005", format!("fn:load-xquery-module: the value for ${name} does not match its declared type")));
            }
        }
        d.globals.borrow_mut().insert(name, v.clone());
    }
    if let (Some((Some(t), _, _)), Some(i)) = (&compiled.context, &context) {
        if !t.matches_in(std::slice::from_ref(i), Some(d)) {
            return Err(XdmError::new("FOQM0005", "fn:load-xquery-module: the context item does not match its declared type"));
        }
    }
    prepare(&compiled, context, d)?;
    // the result: the module's OWN public declarations
    let qname = |prefix: Option<String>, local: &str| xdm::AtomicValue::QName(xdm::QName::new(Some(uri), prefix.as_deref(), local));
    let mut variables = rt::XMap::default();
    for v in module.variables.iter().filter(|v| v.module == uri && !v.private) {
        let local = v.name.rsplit_once('}').map_or(v.name.as_str(), |(_, l)| l);
        let prefix = lib.library.as_ref().and_then(|l| s_of(l, "prefix"));
        variables.entries.push((qname(prefix, local), d.global(&v.name)?));
    }
    let mut functions: Vec<(String, Option<String>, rt::XMap<'d>)> = Vec::new();
    for (i, f) in module.functions.iter().enumerate().filter(|(_, f)| f.module == uri && !f.private) {
        let id = d.register(crate::ctx::Closure::Package { state, f: Arc::clone(&compiled.functions[i].f) });
        let name = xdm::QName::new(Some(uri), f.prefix.as_deref(), &f.local);
        let item = rt::function_item(id, f.params.len(), Some(name), Vec::new());
        let arity = xdm::AtomicValue::Integer((f.params.len() as i64).into());
        match functions.iter_mut().find(|(l, ..)| *l == f.local) {
            Some((_, _, m)) => m.entries.push((arity, item)),
            None => functions.push((f.local.clone(), f.prefix.clone(), rt::XMap::from_entries(vec![(arity, item)]))),
        }
    }
    let mut fmap = rt::XMap::default();
    for (local, prefix, m) in functions {
        fmap.entries.push((qname(prefix, &local), vec![rt::map_item(m)]));
    }
    let mut result = rt::XMap::default();
    result.entries.push((xdm::AtomicValue::string("variables"), vec![rt::map_item(variables)]));
    result.entries.push((xdm::AtomicValue::string("functions"), vec![rt::map_item(fmap)]));
    Ok(vec![rt::map_item(result)])
}
