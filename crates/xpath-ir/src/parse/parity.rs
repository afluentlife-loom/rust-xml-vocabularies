//! plan-0030's parity run, shared by examples/parity.rs and the tests: an
//! export's expressions read by the generated parser, written by the
//! ported IR->JSON in each row's static context, and compared with the IR
//! the export carries, node by node.
//!
//! XQuery (qt3-xquery-cases.json, the CL reader's IR): each row's "ir" and
//! the module members the exporter writes beside it ("language",
//! "settings", "library", "prolog", "externals", "namespaces"). XPath
//! (qt3-universe.json, the CL XPath parser's IR): every case body, every
//! assertion operand that carries IR, every environment select.

use super::peg::Mode;
use super::sx::Sx;
use super::write::{Statics, IMPLICIT_NAMESPACES, XQUERY_PREDECLARED};
use super::actions::XQUF_EVAL;
use super::{read_here as read, ReadOptions};
use crate::json::Json;

#[derive(Clone, Debug)]
pub enum Outcome {
    Same,
    /// The first path that differs, and both sides there.
    Differs(String),
    /// The parse has no IR for it: a production with no action, or an
    /// internal refusal.
    Unsupported(String),
    /// The export carries no IR for it.
    NoOracle,
    /// cl plan-0490: a form of the XQuery Update Facility, in the row's
    /// `expr' or in one of its `steps', refused by its name (the reader's
    /// XQUF_EVAL refusal); the form named.
    Refused(String),
}

impl Outcome {
    pub fn label(&self) -> String {
        match self {
            Outcome::Same => "same".into(),
            Outcome::Differs(_) => "differs".into(),
            Outcome::Unsupported(_) => "unsupported".into(),
            Outcome::NoOracle => "no-oracle".into(),
            Outcome::Refused(_) => "refused-by-name".into(),
        }
    }
    pub fn detail(&self) -> String {
        match self {
            Outcome::Differs(d) | Outcome::Unsupported(d) | Outcome::Refused(d) => d.clone(),
            _ => String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    /// body, operand, select
    pub kind: String,
    pub set: String,
    pub name: String,
    pub outcome: Outcome,
}

fn clip(s: String) -> String {
    if s.chars().count() > 400 {
        s.chars().take(400).collect::<String>() + "…"
    } else {
        s
    }
}

/// The first path at which OURS and THEIRS differ.
pub fn first_difference(path: &str, ours: &Json, theirs: &Json) -> Option<String> {
    match (ours, theirs) {
        (Json::Obj(a), Json::Obj(b)) => {
            let ka: Vec<&String> = a.iter().map(|(k, _)| k).collect();
            let kb: Vec<&String> = b.iter().map(|(k, _)| k).collect();
            if ka != kb {
                return Some(format!("{path}: keys {ka:?} / {kb:?}: {} / {}", clip(ours.to_text()), clip(theirs.to_text())));
            }
            for ((k, x), (_, y)) in a.iter().zip(b.iter()) {
                let h = match (k.as_str(), ours.get("h")) {
                    ("a", Some(Json::Str(h))) => format!("{path}/{h}"),
                    _ => format!("{path}.{k}"),
                };
                if let Some(d) = first_difference(&h, x, y) {
                    return Some(d);
                }
            }
            None
        }
        (Json::Arr(a), Json::Arr(b)) => {
            if a.len() != b.len() {
                return Some(format!("{path}: {} items / {}: {} / {}", a.len(), b.len(), clip(ours.to_text()), clip(theirs.to_text())));
            }
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                if let Some(d) = first_difference(&format!("{path}[{i}]"), x, y) {
                    return Some(d);
                }
            }
            None
        }
        _ if ours == theirs => None,
        _ => Some(format!("{path}: {} / {}", clip(ours.to_text()), clip(theirs.to_text()))),
    }
}

fn pairs(j: Option<&Json>) -> Vec<(String, String)> {
    j.and_then(Json::as_arr)
        .map(|a| {
            a.iter()
                .filter_map(|p| match p.as_arr() {
                    Some([Json::Str(a), Json::Str(b)]) => Some((a.clone(), b.clone())),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn s(j: &Json, k: &str) -> String {
    j.get(k).and_then(Json::as_str).unwrap_or("").to_string()
}

fn xml11(case: &Json) -> bool {
    case.get("dependencies").and_then(|d| d.get("xml-version")).and_then(Json::as_str) == Some("1.1")
}

fn static_error(code: &str) -> Json {
    Json::Obj(vec![("h".into(), Json::Str("static-error".into())), ("a".into(), Json::Arr(vec![Json::Str(code.into())]))])
}

fn env_namespaces(doc: &Json, case: &Json) -> Vec<(String, String)> {
    let env = case.get("env").and_then(Json::as_str);
    env.and_then(|e| doc.get("environments").and_then(|es| es.get(e))).map(|e| pairs(e.get("namespaces"))).unwrap_or_default()
}

fn with(ns: &[(String, String)], extra: &[&[(&str, &str)]]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = ns.to_vec();
    for x in extra {
        v.extend(x.iter().map(|(a, b)| (a.to_string(), b.to_string())));
    }
    v
}

/// One XQuery row: its members as this port writes them, or the refusal.
pub fn xquery_members(doc: &Json, case: &Json) -> Result<Vec<(String, Json)>, String> {
    xquery_members_in(doc, case, false)
}

/// [`xquery_members`] with the text read as XQuery 4.0 when V40 (a qt4tests
/// case: the language it is written in; cl plan-0346, decision 565).
pub fn xquery_members_in(doc: &Json, case: &Json, v40: bool) -> Result<Vec<(String, Json)>, String> {
    let expr = s(case, "expr");
    let envns = env_namespaces(doc, case);
    let default_element = envns.iter().find(|(p, _)| p.is_empty()).map(|(_, u)| u.clone()).unwrap_or_default();
    let envns: Vec<(String, String)> = envns.into_iter().filter(|(p, _)| !p.is_empty()).collect();
    // cl plan-0573: an update export's text is read with the facility on
    let update = doc.get("format").and_then(Json::as_str) == Some("xquf-cases");
    match read(&expr, ReadOptions { mode: Mode::XQuery, xml11: xml11(case), v40, update }) {
        Err(e) if e.code == "unsupported" || e.code == "internal" => Err(e.message),
        // cl plan-0490: a form of the XQuery Update Facility, refused by its
        // name (the reader's XQUF_EVAL), not a static error of the query
        Err(e) if e.code == XQUF_EVAL => Err(format!("{XQUF_EVAL}: {}", e.message)),
        Err(e) => Ok(vec![("ir".into(), static_error(&e.code))]),
        Ok((ir, bindings)) => {
            // cl plan-0517: XQUF 3.0's category rules over the reader's IR
            // (crate::parse::categories), a member of its own — `simple',
            // `updating' or the static error's code — which the parity run
            // does not compare: CL's walker runs at evaluation, and the
            // export's IR of a text it refuses is the plain IR
            let category = match super::categories::category_in(&ir, &bindings) {
                Ok(updating) => if updating { "updating" } else { "simple" }.to_string(),
                Err(e) if e.code == XQUF_EVAL => return Err(format!("{XQUF_EVAL}: {}", e.message)),
                Err(e) => e.code,
            };
            let mut ns = envns.clone();
            if ir.is_form("module") {
                if let (Some(Sx::Str(p)), Some(Sx::Str(u))) = (ir.getf(1, "prefix"), ir.getf(1, "uri")) {
                    ns.push((p.clone(), u.clone()));
                }
            }
            ns.extend(bindings.iter().cloned());
            let st = Statics { namespaces: with(&ns, &[XQUERY_PREDECLARED, IMPLICIT_NAMESPACES]), default_element_namespace: default_element };
            let m = st.module_json(&ir).map_err(|u| format!("untranslatable {}", u.0))?;
            let mut out = vec![("xquf-category".into(), Json::Str(category))];
            if !bindings.is_empty() {
                out.push(("namespaces".into(), Json::Arr(bindings.iter().map(|(p, u)| Json::Arr(vec![Json::Str(p.clone()), Json::Str(u.clone())])).collect())));
            }
            let mut members = m.members;
            with_module_defaults(doc, &mut members);
            out.extend(members);
            out.push(("ir".into(), m.body.unwrap_or(Json::Null)));
            Ok(out)
        }
    }
}

/// cl plan-0548 (decisions 906, 907): the settings a module that declares
/// none carries in the export that states them — the update export from
/// version 3, written with the update facility on, where every module, main
/// or library, carries the facility's default revalidation mode, skip, in its
/// own static context (XQUF 3.0 §5.6, CL's XQ::*MODULE-DEFAULT-SETTINGS*).
/// None for the XQuery export (written with the facility off) or an update
/// export before version 3.
pub fn module_defaults(doc: &Json) -> &'static [(&'static str, &'static str)] {
    let update = doc.get("format").and_then(Json::as_str) == Some("xquf-cases");
    let version = doc.get("version").and_then(|v| v.to_text().parse::<u32>().ok()).unwrap_or(0);
    if update && version >= 3 {
        &[("revalidation", "skip")]
    } else {
        &[]
    }
}

/// Where a module's "settings" stands among its members as CL's
/// MODULE-JSON-FIELDS writes them: after "language", before the rest.
fn settings_position(members: &[(String, Json)]) -> usize {
    usize::from(members.first().is_some_and(|(k, _)| k == "language"))
}

/// MEMBERS (a module's, as [`Statics::module_json`] writes them) with each of
/// [`module_defaults`] the module does not declare set last in its
/// "settings" — innermost, as CL's stamp chain orders it — the member made
/// when it has none.
fn with_module_defaults(doc: &Json, members: &mut Vec<(String, Json)>) {
    let defaults = module_defaults(doc);
    if defaults.is_empty() {
        return;
    }
    let at = match members.iter().position(|(k, _)| k == "settings") {
        Some(i) => i,
        None => {
            let i = settings_position(members);
            members.insert(i, ("settings".into(), Json::Obj(vec![])));
            i
        }
    };
    if let Json::Obj(o) = &mut members[at].1 {
        for (k, v) in defaults {
            if !o.iter().any(|(x, _)| x == k) {
                o.push((k.to_string(), Json::Str(v.to_string())));
            }
        }
    }
}

const MODULE_MEMBERS: &[&str] = &["namespaces", "language", "settings", "library", "prolog", "externals", "ir"];

/// CASE-MODULES-JSON's "module" (or "refused") for one library module
/// file: read as PARSE-XQUERY reads it, written in its own static context
/// (its prefix, its prolog's bindings, the predeclared and implicit ones).
/// V40: read under the 4.0 rules, as the CL engine reads every module
/// under the generation in force (cl plan-0338, decision 541).
pub fn library_module_members(text: &str, xml11: bool, v40: bool) -> Vec<(String, Json)> {
    library_module_members_as(text, xml11, v40, false)
}

/// [`library_module_members`] with the library's own settings as its
/// module's "settings" (which the export does not write): what
/// fn:load-xquery-module compiles a library with (plan-0034 S1).
pub fn library_module_members_with_settings(text: &str, xml11: bool, v40: bool) -> Vec<(String, Json)> {
    library_module_members_as(text, xml11, v40, true)
}

fn library_module_members_as(text: &str, xml11: bool, v40: bool, settings: bool) -> Vec<(String, Json)> {
    match read(text, ReadOptions { mode: Mode::XQuery, xml11, v40, update: false }) {
        Err(e) => vec![("module".into(), Json::Null), ("refused".into(), Json::Str(e.code))],
        Ok((ir, bindings)) => {
            let mut ns = Vec::new();
            if ir.is_form("module") {
                if let (Some(Sx::Str(p)), Some(Sx::Str(u))) = (ir.getf(1, "prefix"), ir.getf(1, "uri")) {
                    ns.push((p.clone(), u.clone()));
                }
            }
            ns.extend(bindings);
            let st = Statics { namespaces: with(&ns, &[XQUERY_PREDECLARED, IMPLICIT_NAMESPACES]), default_element_namespace: String::new() };
            match st.module_json(&ir) {
                Ok(m) => {
                    let mut members = m.members;
                    if let (true, Some(s)) = (settings, m.library_settings) {
                        // where CL's export writes a library's settings since
                        // cl plan-0548 (decision 907)
                        let at = settings_position(&members);
                        members.insert(at, ("settings".into(), s));
                    }
                    vec![("module".into(), Json::Obj(members))]
                }
                Err(u) => vec![("module".into(), Json::Null), ("refused".into(), Json::Str(format!("untranslatable {}", u.0)))],
            }
        }
    }
}

fn modules_difference(doc: &Json, case: &Json) -> Option<String> {
    let theirs = case.get("modules").and_then(Json::as_arr)?;
    for (i, m) in theirs.iter().enumerate() {
        if m.get("file").is_none_or(|f| *f == Json::Null) {
            continue; // no file to read: not a parse (module-URIs-4)
        }
        // cl plan-0536 (decision 971): CL's reader refused the module naming
        // no code — `refused' a tool's fallback, marked: a refusal of ours
        // is the same reading whatever its code, a module we read is not
        if crate::export::is_fallback(m) {
            let file = s(m, "file");
            let b64 = doc.get("documents").and_then(|d| d.get(&file)).and_then(|d| d.get("base64")).and_then(Json::as_str);
            let Some(bytes) = b64.and_then(crate::export::base64_decode) else { return Some(format!("modules[{i}]: no document {file}")) };
            let ours = library_module_members(&String::from_utf8_lossy(&bytes), xml11(case), false);
            if ours.iter().any(|(k, _)| k == "refused") {
                continue;
            }
            return Some(format!("modules[{i}]: CL refused {file} naming no code; read here"));
        }
        let file = s(m, "file");
        let b64 = doc.get("documents").and_then(|d| d.get(&file)).and_then(|d| d.get("base64")).and_then(Json::as_str);
        let Some(bytes) = b64.and_then(crate::export::base64_decode) else { return Some(format!("modules[{i}]: no document {file}")) };
        let text = String::from_utf8_lossy(&bytes).to_string();
        // cl plan-0548 (decision 907): the export writes a library's own
        // settings (the stamps on its declarations) from then on, so they are
        // compared when its module carries them; an export from before writes
        // none, and the library's members are compared without them
        let carried = m.get("module").is_some_and(|x| x.get("settings").is_some());
        let mut ours = if carried {
            library_module_members_with_settings(&text, xml11(case), false)
        } else {
            library_module_members(&text, xml11(case), false)
        };
        if carried {
            for (k, v) in ours.iter_mut() {
                if let (true, Json::Obj(members)) = (k == "module", v) {
                    with_module_defaults(doc, members);
                }
            }
        }
        for (k, v) in &ours {
            if let Some(d) = first_difference(&format!("modules[{i}].{k}"), v, m.get(k).unwrap_or(&Json::Null)) {
                return Some(d);
            }
        }
    }
    None
}

/// Every row of an XQuery export, on one thread with the parser's stack.
pub fn xquery_rows(doc: &Json) -> Vec<Row> {
    on_parser_stack(|| xquery_rows_here(doc))
}

fn on_parser_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    super::on_stack(super::STACK, f).expect("no panic")
}

fn xquery_rows_here(doc: &Json) -> Vec<Row> {
    let mut rows = Vec::new();
    for case in doc.get("cases").and_then(Json::as_arr).unwrap_or(&[]) {
        let outcome = if let Some(r) = steps_refused(doc, case) {
            r
        } else if case.get("ir").is_none_or(|j| *j == Json::Null) {
            Outcome::NoOracle
        } else {
            match xquery_members(doc, case) {
                Err(e) if e.starts_with(XQUF_EVAL) => Outcome::Refused(e),
                Err(e) => Outcome::Unsupported(e),
                Ok(ours) => {
                    let theirs_static = case.get("ir").and_then(|j| j.get("h")).and_then(Json::as_str) == Some("static-error");
                    // cl plan-0536 (decision 971): a static error CL's reader
                    // wrote naming no code (its `a' a fallback, marked) is
                    // matched by any static error of ours, never by its code
                    let ours_static = ours.iter().find(|(x, _)| x == "ir").is_some_and(|(_, v)| v.get("h").and_then(Json::as_str) == Some("static-error"));
                    if theirs_static && ours_static && case.get("ir").is_some_and(crate::export::is_fallback) {
                        rows.push(Row { kind: "body".into(), set: s(case, "set"), name: s(case, "name"), outcome: Outcome::Same });
                        continue;
                    }
                    let mut d = None;
                    for k in MODULE_MEMBERS {
                        if theirs_static && *k != "ir" {
                            continue;
                        }
                        let o = ours.iter().find(|(x, _)| x == k).map(|(_, v)| v);
                        if theirs_static && o.is_none() {
                            continue;
                        }
                        let t = case.get(k);
                        if o.is_none() && t.is_none() {
                            continue;
                        }
                        d = first_difference(k, o.unwrap_or(&Json::Null), t.unwrap_or(&Json::Null));
                        if d.is_some() {
                            break;
                        }
                    }
                    if d.is_none() && !theirs_static {
                        d = modules_difference(doc, case);
                    }
                    match d {
                        None => Outcome::Same,
                        Some(d) => Outcome::Differs(d),
                    }
                }
            }
        };
        rows.push(Row { kind: "body".into(), set: s(case, "set"), name: s(case, "name"), outcome });
    }
    rows
}

/// cl plan-0490 (decision 791): a multi-step row's `steps' (the update
/// export's earlier queries) read in order before its `expr' is compared.
/// A step has no IR oracle (cl plan-0489 S1): it is read, and the first
/// one the reader refuses decides the row — by the facility's name, or
/// unsupported. None when every step reads.
fn steps_refused(doc: &Json, case: &Json) -> Option<Outcome> {
    for (i, step) in case.get("steps").and_then(Json::as_arr).unwrap_or(&[]).iter().enumerate() {
        let Json::Obj(mut members) = case.clone() else { return Some(Outcome::Unsupported("a row that is not an object".into())) };
        members.retain(|(k, _)| k != "expr");
        members.push(("expr".into(), step.clone()));
        match xquery_members(doc, &Json::Obj(members)) {
            Err(e) if e.starts_with(XQUF_EVAL) => return Some(Outcome::Refused(format!("step {}: {e}", i + 1))),
            Err(e) => return Some(Outcome::Unsupported(format!("step {}: {e}", i + 1))),
            Ok(_) => {}
        }
    }
    None
}

/// One XPath expression read in XPath mode and written in ST's static
/// context, on the parser's stack.
pub fn xpath_json(text: &str, xml11: bool, st: &Statics) -> Result<Json, String> {
    on_parser_stack(|| xpath_json_here(text, xml11, st))
}

fn xpath_json_here(text: &str, xml11: bool, st: &Statics) -> Result<Json, String> {
    match read(text, ReadOptions { mode: Mode::XPath, xml11, v40: false, update: false }) {
        Err(e) if e.code == "unsupported" || e.code == "internal" => Err(e.message),
        Err(e) => Ok(static_error(&e.code)),
        Ok((ir, _)) => st.ir(&ir).map_err(|u| format!("untranslatable {}", u.0)),
    }
}

fn compare(ours: Result<Json, String>, theirs: &Json) -> Outcome {
    match ours {
        Err(e) => Outcome::Unsupported(e),
        Ok(o) => match first_difference("ir", &o, theirs) {
            None => Outcome::Same,
            Some(d) => Outcome::Differs(d),
        },
    }
}

fn operands<'a>(e: &'a Json, acc: &mut Vec<&'a Json>) {
    if let Some(k) = e.get("kind").and_then(Json::as_str) {
        if matches!(k, "eq" | "deep-equal" | "permutation" | "assert") && e.get("value").is_some() && e.get("ir").is_some() {
            acc.push(e);
        }
    }
    for p in e.get("parts").and_then(Json::as_arr).unwrap_or(&[]) {
        operands(p, acc);
    }
}

/// Every expression of an XPath export, on one thread with the parser's
/// stack, against the IR the export itself carries (src/parser's).
pub fn xpath_rows(doc: &Json) -> Vec<Row> {
    on_parser_stack(|| xpath_rows_here(doc, None))
}

/// [`xpath_rows`] against ORACLE, qt3-xpath-oracle.json (plan-0035: the
/// universe read by the CL XPath mode; plan-0039 S0, the ports' parity
/// target since 2026-10-29): each case body's IR, its operands' and its
/// environment's selects', looked up there by case, by position and by
/// environment. A row the oracle does not carry is NoOracle.
pub fn xpath_rows_against(doc: &Json, oracle: &Json) -> Vec<Row> {
    on_parser_stack(|| xpath_rows_here(doc, Some(&OracleIndex::of(oracle))))
}

/// The oracle file by case (set, name) and by environment id.
struct OracleIndex<'a> {
    cases: std::collections::HashMap<(String, String), &'a Json>,
    environments: Option<&'a Json>,
}

impl<'a> OracleIndex<'a> {
    fn of(oracle: &'a Json) -> OracleIndex<'a> {
        let cases = oracle.get("cases").and_then(Json::as_arr).unwrap_or(&[]).iter().map(|c| ((s(c, "set"), s(c, "name")), c)).collect();
        OracleIndex { cases, environments: oracle.get("environments") }
    }

    fn case(&self, set: &str, name: &str) -> Option<&'a Json> {
        self.cases.get(&(set.to_string(), name.to_string())).copied()
    }

    /// The oracle's IR for TEXT, the Ith expression of LIST, when the
    /// texts agree.
    fn nth(list: Option<&'a Json>, i: usize, text: &str) -> Option<&'a Json> {
        let e = list?.as_arr()?.get(i)?;
        (e.get("text").and_then(Json::as_str) == Some(text)).then(|| e.get("ir")).flatten().filter(|j| **j != Json::Null)
    }
}

fn xpath_rows_here(doc: &Json, oracle: Option<&OracleIndex<'_>>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut seen_env = std::collections::HashSet::new();
    for case in doc.get("cases").and_then(Json::as_arr).unwrap_or(&[]) {
        let envns = env_namespaces(doc, case);
        let default_element = envns.iter().find(|(p, _)| p.is_empty()).map(|(_, u)| u.clone()).unwrap_or_default();
        // the environment's prefixes, then the route's in an XQuery-only set
        // (the row's "static-namespaces", cl plan-0220; cl plan-0234)
        let mut ns: Vec<(String, String)> = envns.into_iter().filter(|(p, _)| !p.is_empty()).collect();
        ns.extend(pairs(case.get("static-namespaces")));
        let st = Statics { namespaces: with(&ns, &[IMPLICIT_NAMESPACES]), default_element_namespace: default_element };
        let (set, name) = (s(case, "set"), s(case, "name"));
        let x11 = xml11(case);
        let target = oracle.map(|o| o.case(&set, &name));
        let body_ir = match target {
            None => case.get("ir"),
            Some(c) => c.and_then(|c| c.get("ir")),
        };
        let body = match body_ir {
            None | Some(Json::Null) => Outcome::NoOracle,
            Some(t) => compare(xpath_json_here(&s(case, "expr"), x11, &st), t),
        };
        rows.push(Row { kind: "body".into(), set: set.clone(), name: name.clone(), outcome: body });
        let mut acc = Vec::new();
        if let Some(e) = case.get("expect") {
            operands(e, &mut acc);
        }
        for (i, o) in acc.into_iter().enumerate() {
            let text = s(o, "value");
            let ir = match target {
                None => o.get("ir"),
                Some(c) => OracleIndex::nth(c.and_then(|c| c.get("operands")), i, &text),
            };
            let out = match ir {
                None => Outcome::NoOracle,
                Some(ir) => compare(xpath_json_here(&text, x11, &st), ir),
            };
            rows.push(Row { kind: "operand".into(), set: set.clone(), name: name.clone(), outcome: out });
        }
        if let Some(env) = case.get("env").and_then(Json::as_str) {
            if seen_env.insert(env.to_string()) {
                let e = doc.get("environments").and_then(|es| es.get(env)).cloned().unwrap_or(Json::Null);
                let est = Statics { namespaces: with(&pairs(e.get("namespaces")).into_iter().filter(|(p, _)| !p.is_empty()).collect::<Vec<_>>(), &[IMPLICIT_NAMESPACES]), default_element_namespace: String::new() };
                let mut selects: Vec<(String, &Json)> = Vec::new();
                for prm in e.get("params").and_then(Json::as_arr).unwrap_or(&[]) {
                    if let (Some(sel), Some(ir)) = (prm.get("select").and_then(Json::as_str), prm.get("ir")) {
                        if *ir != Json::Null {
                            selects.push((sel.to_string(), ir));
                        }
                    }
                }
                if let Some(ci) = e.get("context-item") {
                    if let (Some(sel), Some(ir)) = (ci.get("select").and_then(Json::as_str), ci.get("ir")) {
                        if *ir != Json::Null {
                            selects.push((sel.to_string(), ir));
                        }
                    }
                }
                for (i, (sel, ir)) in selects.into_iter().enumerate() {
                    let ir = match oracle {
                        None => Some(ir),
                        Some(o) => OracleIndex::nth(o.environments.and_then(|es| es.get(env)), i, &sel),
                    };
                    let outcome = match ir {
                        None => Outcome::NoOracle,
                        Some(ir) => compare(xpath_json_here(&sel, false, &est), ir),
                    };
                    rows.push(Row { kind: "select".into(), set: "env".into(), name: env.to_string(), outcome });
                }
            }
        }
    }
    rows
}

/// Every universe expression's text and XML version: bodies, the operands
/// that carry IR, the selects (H3's input).
pub fn universe_texts(doc: &Json) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut seen_env = std::collections::HashSet::new();
    for case in doc.get("cases").and_then(Json::as_arr).unwrap_or(&[]) {
        let x11 = xml11(case);
        out.push((s(case, "expr"), x11));
        let mut acc = Vec::new();
        if let Some(e) = case.get("expect") {
            operands(e, &mut acc);
        }
        out.extend(acc.into_iter().map(|o| (s(o, "value"), x11)));
        if let Some(env) = case.get("env").and_then(Json::as_str) {
            if seen_env.insert(env.to_string()) {
                let e = doc.get("environments").and_then(|es| es.get(env)).cloned().unwrap_or(Json::Null);
                for prm in e.get("params").and_then(Json::as_arr).unwrap_or(&[]) {
                    if let (Some(sel), Some(ir)) = (prm.get("select").and_then(Json::as_str), prm.get("ir")) {
                        if *ir != Json::Null {
                            out.push((sel.to_string(), false));
                        }
                    }
                }
                if let Some(ci) = e.get("context-item") {
                    if let (Some(sel), Some(ir)) = (ci.get("select").and_then(Json::as_str), ci.get("ir")) {
                        if *ir != Json::Null {
                            out.push((sel.to_string(), false));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Read every text in XPath mode to IR, on the parser's stack; the count
/// refused.
pub fn read_all_xpath(texts: &[(String, bool)]) -> usize {
    on_parser_stack(|| texts.iter().filter(|(t, x11)| read(t, ReadOptions { mode: Mode::XPath, xml11: *x11, v40: false, update: false }).is_err()).count())
}
