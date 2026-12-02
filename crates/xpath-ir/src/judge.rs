//! The differential's judge (plan-0012 S3, widened by plan-0018 S1): one
//! exported case compiled, evaluated and checked against its expectation,
//! by the rules Swift's QT3ConformanceTests uses — `satisfies`,
//! `errorCodes`, `acceptsValue`, `matchesLiteral` — and, for version 2,
//! its QT3Bridge: the environment a case runs in (`environment(for:)`) and
//! the assertion kinds version 2 carries (deep-equal, permutation, assert
//! over `$result`, not, assert-xml as trees). Mirrored, not redesigned, so
//! the two ports are judged alike on the same export.
//!
//! Every case gets exactly one [`Verdict`]. A case the plan does not cover
//! is NOT YET with its cause (a missing function, a missing head, a type
//! rule, an unsupported collation, an environment it cannot load), never a
//! pass and never a wrong answer.

use crate::ctx::{DocSource, Dyn};
use crate::export::{Env, Export};
use crate::funcs::{self, CODEPOINT};
use crate::ir::{Case, DecodeError, Expect, Ir};
use crate::plan::{compile, CompileError, StaticContext, NOT_YET};
use std::collections::{BTreeMap, HashMap};
use xdm::arena::TreeArena;
use xdm::rt::{self, Item};
use xdm::{NodeKind, XdmError};

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Pass,
    Fail(String),
    NotYet { bucket: String, key: String },
}

/// What a version-2 export supplies its cases: the files by path, the
/// environments by id, the URIs that name the files.
#[derive(Default)]
pub struct Suite {
    pub files: BTreeMap<String, Vec<u8>>,
    pub envs: BTreeMap<String, Env>,
    /// A `<source uri>` or `<resource uri>` → its path under the corpus.
    pub declared: HashMap<String, String>,
    /// A `<resource uri>` → the encoding it declares.
    pub encodings: HashMap<String, String>,
    pub virtual_root: String,
    /// A case's library modules by its name: (target namespace, path), as
    /// its <module uri file> declare them (plan-0034; the universe's from
    /// its supplement, [`Suite::add_modules`]).
    pub modules: HashMap<String, Vec<(String, String)>>,
    /// The cases are the QT4 corpus's (the export's "corpus" qt4tests-…),
    /// so each is judged in a 4.0 static context (plan-0099 S3); every
    /// other export's in 3.1's.
    pub xp40: bool,
    /// The run's environment variables, the header's "environment-variables"
    /// in its order (cl plan-0231, decision 375: the constant the CL driver
    /// binds as FN::*ENVIRONMENT-VARIABLES* for every case); none when the
    /// export has no such member (cl plan-0249).
    pub environment_variables: Vec<(String, String)>,
}

impl Suite {
    pub fn of(export: &Export) -> Result<Suite, DecodeError> {
        let envs = export.envs()?;
        let mut declared = HashMap::new();
        let mut encodings = HashMap::new();
        for e in envs.values() {
            for r in &e.resources {
                if let (Some(u), Some(enc)) = (&r.uri, &r.encoding) {
                    encodings.insert(u.clone(), enc.clone());
                }
            }
        }
        for e in envs.values() {
            for (uri, file) in e.sources.iter().map(|s| (&s.uri, &s.file)).chain(e.resources.iter().map(|r| (&r.uri, &r.file))) {
                if let (Some(u), Some(f)) = (uri, file) {
                    declared.insert(u.clone(), f.clone());
                }
            }
        }
        let xp40 = export.header.iter().any(|(k, v)| k == "corpus" && v.as_str().is_some_and(|c| c.starts_with("qt4tests")));
        let environment_variables = match export.header.iter().find(|(k, _)| k == "environment-variables") {
            Some((_, crate::json::Json::Obj(vars))) => vars.iter().filter_map(|(n, v)| Some((n.clone(), v.as_str()?.to_string()))).collect(),
            _ => Vec::new(),
        };
        Ok(Suite { files: export.files()?, envs, declared, encodings, virtual_root: export.virtual_root().to_string(), modules: HashMap::new(), xp40, environment_variables })
    }

    /// The universe's SUPPLEMENT (tests/data/qt3-universe-modules.json,
    /// tools/emit-universe-modules.py): each case's module table, and the
    /// module files' text, which the version-3 export does not carry.
    pub fn add_modules(&mut self, supplement: &crate::json::Json) {
        use crate::json::Json;
        if let Some(Json::Obj(cases)) = supplement.get("cases") {
            for (name, table) in cases {
                let t = table.as_arr().unwrap_or(&[]).iter().filter_map(|m| Some((m.get("uri")?.as_str()?.to_string(), m.get("file")?.as_str()?.to_string()))).collect();
                self.modules.insert(name.clone(), t);
            }
        }
        if let Some(Json::Obj(files)) = supplement.get("files") {
            for (path, text) in files {
                if let Some(t) = text.as_str() {
                    self.files.entry(path.clone()).or_insert_with(|| t.as_bytes().to_vec());
                }
            }
        }
    }
}

impl DocSource for Suite {
    fn path_of(&self, uri: &str) -> Option<String> {
        if let Some(p) = self.declared.get(uri) {
            return Some(p.clone());
        }
        uri.strip_prefix(self.virtual_root.as_str()).map(str::to_string)
    }

    fn bytes(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(Vec::as_slice)
    }

    fn encoding_of(&self, uri: &str) -> Option<String> {
        self.encodings.get(uri).cloned()
    }

    fn uri_of(&self, path: &str) -> String {
        format!("{}{path}", self.virtual_root)
    }
}

/// Every error code EXPECT accepts, at any depth (Swift's `errorCodes`).
pub fn error_codes(e: &Expect) -> Vec<String> {
    match e {
        Expect::Error(c) => vec![c.clone()],
        Expect::AllOf(ps) | Expect::AnyOf(ps) => ps.iter().flat_map(error_codes).collect(),
        _ => vec![],
    }
}

/// Whether any branch accepts a value (Swift's `acceptsValue`).
pub fn accepts_value(e: &Expect) -> bool {
    match e {
        Expect::Error(_) => false,
        Expect::AllOf(ps) | Expect::AnyOf(ps) => ps.iter().any(accepts_value),
        _ => true,
    }
}

pub(crate) fn joined(result: &[Item<'_>]) -> Result<String, String> {
    result
        .iter()
        .map(|i| i.string_value().map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()
        .map(|v| v.join(" "))
}

/// fn:normalize-space's rule (XML's white space: space, tab, CR, LF), what
/// the CL driver's QT3-NORMALIZE-SPACE applies.
fn normalize_space(s: &str) -> String {
    s.split([' ', '\t', '\n', '\r']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Swift's `Double(String)`: a decimal or exponent number, or inf / nan.
fn swift_double(s: &str) -> Option<f64> {
    if s.is_empty() || s.trim() != s {
        return None;
    }
    s.parse::<f64>().ok()
}

/// assert-eq's operand is an XPath literal in text form (Swift's
/// `matchesLiteral`): a quoted string, an `xs:T(…)` constructor compared
/// by its lexical form (or as a number), a number compared as a number,
/// otherwise the text.
pub fn matches_literal(result: &[Item<'_>], literal: &str) -> Result<bool, String> {
    let actual = joined(result)?;
    let trimmed = literal.trim();
    let quoted = |s: &str| s.len() >= 2 && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')));
    if quoted(trimmed) {
        return Ok(actual == trimmed[1..trimmed.len() - 1]);
    }
    if trimmed.starts_with("xs:") && trimmed.ends_with(')') {
        if let Some(open) = trimmed.find('(') {
            let mut inner = &trimmed[open + 1..trimmed.len() - 1];
            if quoted(inner) {
                inner = &inner[1..inner.len() - 1];
            }
            if let (Some(w), Some(g)) = (swift_double(inner), swift_double(&actual)) {
                return Ok(w == g);
            }
            return Ok(actual == inner);
        }
    }
    if let (Some(e), Some(a)) = (swift_double(trimmed), swift_double(&actual)) {
        return Ok(e == a);
    }
    Ok(actual == trimmed)
}

#[derive(Debug)]
pub enum JudgeError {
    Raised(XdmError),
    Text(String),
    NotYet(String, String),
}

/// Where an expectation's operand IR is evaluated: the case's dynamic
/// context (its closures, its documents), with `$result` bound for
/// `assert`.
pub struct Judging<'a, 'd> {
    /// The serialization parameters an XQuery module declares (plan-0032):
    /// Some judges the serialization assertions, None leaves them not yet
    /// (the universe's rows, as before).
    pub serialization: Option<&'a [(String, String)]>,
    pub dynx: &'a Dyn<'d>,
}

impl<'d> Judging<'_, 'd> {
    /// The operand's value, evaluated as the CL driver evaluates it: no
    /// context item, `$result` the result. Err(None) when it raises (a
    /// "no", never a pass), Err(Some) when it is not yet covered.
    fn operand(&self, ir: &Ir, result: Option<&[Item<'d>]>) -> Result<Vec<Item<'d>>, Option<(String, String)>> {
        // an assertion of a QT4 case is read where its query is: with EXPath
        // Binary as the engine loads it beside the corpus (cl plan-0353 G2)
        let mut sc = StaticContext { xp40: self.dynx.xp40.get(), expath_binary: self.dynx.xp40.get(), ..StaticContext::default() };
        if let Some(r) = result {
            sc.globals.push("result".into());
            self.dynx.globals.borrow_mut().insert("result".into(), r.to_vec());
        }
        let plan = match compile(ir, &sc) {
            Ok(p) => p,
            Err(CompileError::NotYet { bucket, key }) => return Err(Some((bucket.to_string(), key))),
            Err(CompileError::Static(_)) => return Err(None),
        };
        let context = match result {
            Some([one]) => Some(one.clone()),
            _ => None,
        };
        match plan.evaluate_in(context, self.dynx) {
            Ok(v) => Ok(v),
            Err(e) if e.code == NOT_YET => {
                let (b, k) = e.message.split_once(": ").unwrap_or(("type rule", &e.message));
                Err(Some((b.to_string(), k.to_string())))
            }
            Err(_) => Err(None),
        }
    }
}

/// Does RESULT satisfy EXPECT (Swift's `satisfies`)? Err when the judge
/// itself cannot read the expectation.
pub fn satisfies<'d>(result: &[Item<'d>], expect: &Expect, sc: &StaticContext, j: &Judging<'_, 'd>) -> Result<bool, JudgeError> {
    let operand = |ir: &Ir, with_result: bool| -> Result<Option<Vec<Item<'d>>>, JudgeError> {
        match j.operand(ir, if with_result { Some(result) } else { None }) {
            Ok(v) => Ok(Some(v)),
            Err(None) => Ok(None),
            Err(Some((b, k))) => Err(JudgeError::NotYet(b, k)),
        }
    };
    Ok(match expect {
        Expect::Empty => result.is_empty(),
        Expect::True => rt::ebv(result).map_err(JudgeError::Raised)?,
        Expect::False => !rt::ebv(result).map_err(JudgeError::Raised)?,
        Expect::Count(n) => result.len().to_string() == *n,
        // normalize-space asked: both sides normalized, as the CL driver
        // does (QT3-NORMALIZE-SPACE on the result string and the text)
        Expect::StringValue(v, true) => normalize_space(&joined(result).map_err(JudgeError::Text)?) == normalize_space(v),
        Expect::StringValue(v, false) => joined(result).map_err(JudgeError::Text)? == *v,
        Expect::Eq(lit, ir) => {
            if matches_literal(result, lit).map_err(JudgeError::Text)? {
                return Ok(true);
            }
            // version 2: the operand's IR compared with `eq`, what QT3 says
            // assert-eq means; an error is a no
            match (ir, result) {
                (Some(Some(ir)), [Item::Atomic(_)]) => match operand(ir, false)? {
                    Some(want) => matches!(funcs::value_compare(result, &want, rt::Cmp::Eq).as_deref(), Ok([Item::Atomic(xdm::AtomicValue::Boolean(true))])),
                    None => false,
                },
                _ => false,
            }
        }
        Expect::DeepEqual(_, ir) => match operand(ir, false)? {
            Some(want) => funcs::deep_equal(result, &want).unwrap_or(false),
            None => false,
        },
        Expect::Permutation(_, ir) => match operand(ir, false)? {
            Some(mut pool) if pool.len() == result.len() => {
                for item in result {
                    match pool.iter().position(|p| funcs::deep_equal(std::slice::from_ref(item), std::slice::from_ref(p)).unwrap_or(false)) {
                        Some(i) => {
                            pool.swap_remove(i);
                        }
                        None => return Ok(false),
                    }
                }
                true
            }
            _ => false,
        },
        Expect::Assert(_, ir) => match operand(ir, true)? {
            Some(v) => rt::ebv(&v).unwrap_or(false),
            None => false,
        },
        Expect::Not(ps) => match ps.first() {
            Some(p) => !satisfies(result, p, sc, j)?,
            None => false,
        },
        Expect::Xml { value, .. } => matches_xml(result, value),
        Expect::SerializationError(code) => match j.serialization {
            None => return Err(JudgeError::NotYet("assertion".into(), "serialization-error (no serializer is judged)".into())),
            Some(params) => match crate::serfn::serialize_declared(result, params) {
                Ok(_) => false,
                Err(e) => error_codes(&Expect::Error(code.clone())).iter().any(|c| c == "*" || *c == e.code),
            },
        },
        Expect::SerializationMatches(pattern, flags) => match j.serialization {
            None => return Err(JudgeError::NotYet("assertion".into(), "serialization-matches (no serializer is judged)".into())),
            Some(params) => {
                let text = crate::serfn::serialize_declared(result, params).map_err(JudgeError::Raised)?;
                let re = xdm::regex::compile(pattern, flags.as_deref().unwrap_or("")).map_err(|e| JudgeError::Text(format!("the assertion's pattern: {e}")))?;
                re.is_match(&text).map_err(JudgeError::Raised)?
            }
        },
        Expect::Type(t) => match crate::types::seq_type(t, sc) {
            Ok(st) => st.matches_in(result, Some(j.dynx)),
            Err(CompileError::Static(e)) => return Err(JudgeError::Raised(e)),
            Err(CompileError::NotYet { bucket, key }) => return Err(JudgeError::NotYet(bucket.to_string(), key)),
        },
        Expect::AllOf(ps) => {
            for p in ps {
                if !satisfies(result, p, sc, j)? {
                    return Ok(false);
                }
            }
            true
        }
        Expect::AnyOf(ps) => {
            for p in ps {
                if satisfies(result, p, sc, j)? {
                    return Ok(true);
                }
            }
            false
        }
        // a value where an error was asserted, inside a compound
        Expect::Error(_) => false,
    })
}

/// assert-xml, judged as the CL driver judges it (test/qt3-driver.lisp
/// with test/xslt30-driver.lisp's TREES-EQUAL-P): the expected XML (a
/// leading XML declaration stripped) parsed inside a wrapper, of whose
/// children only the significant ones compare when there is exactly one
/// that is not whitespace-only text; the result as nodes — a document its
/// children, each run of atomic values one text node joined by spaces.
/// Within elements whitespace-only text is dropped and adjacent text
/// coalesced; attributes compare as sets by name and value; prefixes are
/// ignored. An expected text that does not parse is a no.
pub fn matches_xml(result: &[Item<'_>], expected: &str) -> bool {
    let text = match expected.strip_prefix("<?xml").and_then(|r| r.find("?>").map(|e| &r[e + 2..])) {
        Some(rest) => rest.trim_start_matches([' ', '\t', '\n', '\r']),
        None => expected,
    };
    let Ok(wrapper) = xdm::Document::parse(&format!("<qt3-wrap>{text}</qt3-wrap>")) else { return false };
    let Some(root) = wrapper.root_ref().children().find(|c| c.kind() == NodeKind::Element) else { return false };
    let kids: Vec<X<'_>> = root.children().map(X::Node).collect();
    let significant: Vec<X<'_>> = kids.iter().filter(|k| !k.blank()).cloned().collect();
    let want = if significant.len() == 1 { significant } else { kids };
    let mut got: Vec<X<'_>> = Vec::new();
    let mut atoms: Vec<String> = Vec::new();
    let flush = |atoms: &mut Vec<String>, got: &mut Vec<X<'_>>| {
        if !atoms.is_empty() {
            got.push(X::Text(atoms.join(" ")));
            atoms.clear();
        }
    };
    for i in result {
        match i {
            Item::Atomic(a) => atoms.push(a.string_value()),
            Item::Node(n) if n.kind() == NodeKind::Document => {
                flush(&mut atoms, &mut got);
                got.extend(n.children().map(X::Node));
            }
            Item::Node(n) => {
                flush(&mut atoms, &mut got);
                got.push(X::Node(*n));
            }
            _ => return false,
        }
    }
    flush(&mut atoms, &mut got);
    trees_equal(&want, &got)
}

/// A node of an assert-xml comparison, or text made of atomic values or
/// coalesced from adjacent text nodes.
#[derive(Clone)]
enum X<'d> {
    Node(xdm::NodeRef<'d>),
    Text(String),
}

impl X<'_> {
    fn text(&self) -> Option<String> {
        match self {
            X::Text(t) => Some(t.clone()),
            X::Node(n) if n.kind() == NodeKind::Text => Some(n.string_value()),
            _ => None,
        }
    }

    fn blank(&self) -> bool {
        self.text().is_some_and(|t| t.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')))
    }
}

/// An element's children without whitespace-only text, adjacent text
/// coalesced.
fn significant_children(n: xdm::NodeRef<'_>) -> Vec<X<'_>> {
    let mut out: Vec<X<'_>> = Vec::new();
    for c in n.children().map(X::Node).filter(|x| !x.blank()) {
        match (out.last_mut(), c.text()) {
            (Some(last), Some(t)) if last.text().is_some() => *last = X::Text(last.text().unwrap_or_default() + &t),
            _ => out.push(c),
        }
    }
    out
}

fn trees_equal(a: &[X<'_>], b: &[X<'_>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x_equal(x, y))
}

fn x_equal(a: &X<'_>, b: &X<'_>) -> bool {
    if let (Some(s), Some(t)) = (a.text(), b.text()) {
        return s == t;
    }
    let (X::Node(p), X::Node(q)) = (a, b) else { return false };
    let name = |n: xdm::NodeRef<'_>| n.name().map(|q| (q.namespace.as_deref().unwrap_or("").to_string(), q.local.to_string()));
    match (p.kind(), q.kind()) {
        (NodeKind::Element, NodeKind::Element) => {
            let (pa, qa): (Vec<_>, Vec<_>) = (p.attributes().collect(), q.attributes().collect());
            name(*p) == name(*q)
                && pa.len() == qa.len()
                && pa.iter().all(|x| qa.iter().any(|y| name(*x) == name(*y) && x.string_value() == y.string_value()))
                && trees_equal(&significant_children(*p), &significant_children(*q))
        }
        (NodeKind::Comment, NodeKind::Comment) => p.string_value() == q.string_value(),
        (NodeKind::ProcessingInstruction, NodeKind::ProcessingInstruction) => name(*p) == name(*q) && p.string_value() == q.string_value(),
        (NodeKind::Attribute, NodeKind::Attribute) => name(*p) == name(*q) && p.string_value() == q.string_value(),
        _ => false,
    }
}

pub(crate) fn not_yet(bucket: &str, key: impl Into<String>) -> Verdict {
    Verdict::NotYet { bucket: bucket.to_string(), key: key.into() }
}

/// An error raised by compile or evaluation, judged.
pub(crate) fn judge_error(e: &XdmError, expect: &Expect) -> Verdict {
    // an error raised because a corpus file is not in the export
    // (crate::docs::NOT_EXPORTED) is never judged, pass or fail: the CL
    // engine read the corpus, and the case's verdict depends on a file this
    // side does not have
    if e.message.contains(crate::docs::NOT_EXPORTED) {
        return not_yet("environment", "a corpus file the export does not carry");
    }
    // the kernel's own limits (crate::plan::KERNEL_LIMIT): a pass only
    // where the case accepts the code, never a failure
    if let Some(what) = e.message.strip_suffix(crate::plan::KERNEL_LIMIT) {
        if !error_codes(expect).iter().any(|c| c == &e.code || c == "*") {
            return not_yet("type rule", what.trim_end());
        }
    }
    judge_error_inner(e, expect)
}

fn judge_error_inner(e: &XdmError, expect: &Expect) -> Verdict {
    if e.code == NOT_YET {
        let (b, k) = e.message.split_once(": ").unwrap_or(("type rule", &e.message));
        return not_yet(b, k);
    }
    // the kernel's own refusal by name (xdm::regex: a Unicode block escape
    // "is not implemented by the compiled tier") is a not-yet, like NOTYET:
    // no answer, and named
    if e.code == "XTDE0000" && e.message.contains("not implemented") {
        let key = match e.message.find("\\p{Is") {
            Some(_) => "regex: Unicode block escapes (\\p{Is…})".to_string(),
            None => e.message.clone(),
        };
        return not_yet("kernel refusal", key);
    }
    let accepted = error_codes(expect);
    if e.code == "FOCH0002" && accepted.is_empty() {
        // Swift's own bucket: a collation this side does not support is a
        // conforming FOCH0002, neither a pass nor a failure.
        return not_yet("collation", "unsupported collation (conforming FOCH0002)");
    }
    if !accepted.is_empty() {
        // QT3's codes: `*` any error; `Q{uri}local` a code in a namespace
        // (fn:error's own); a bare NCName a code in err:
        let matches = |c: &String| match c.strip_prefix("Q{").and_then(|r| r.split_once('}')) {
            _ if c.is_empty() || c == "*" => true,
            Some((uri, local)) => e.namespace() == uri && e.code == local,
            None => *c == e.code && e.name.is_none(),
        };
        if accepted.iter().any(matches) {
            Verdict::Pass
        } else {
            Verdict::Fail(format!("wanted {}, raised {}", accepted.join("|"), e.code))
        }
    } else {
        Verdict::Fail(format!("unexpected {e}"))
    }
}

/// One version-1 case, start to finish: no environment.
pub fn run_case(case: &Case) -> Verdict {
    run_case_in(&Suite::default(), case)
}

/// A case whose JSON did not decode, E why: not yet by the XQuery Update
/// Facility's name when its IR holds a form of the facility (an `xquf-'
/// head: cl plan-0490, the expression rule that replaced the set rule),
/// else not yet `decode'.
pub fn decode_not_yet(e: &crate::ir::DecodeError) -> Verdict {
    match e {
        crate::ir::DecodeError::UnsupportedHead(h) if h.starts_with("xquf-") => not_yet(crate::plan::XQUF_EVAL.0, h.clone()),
        e => not_yet("decode", format!("{e:?}")),
    }
}

/// One case of SUITE's export, start to finish.
pub fn run_case_in(suite: &Suite, case: &Case) -> Verdict {
    if let Some(reason) = case.v2.as_ref().and_then(|v| v.unsupported.as_ref()) {
        return not_yet("export", reason.clone());
    }
    let (Some(ir), Some(expect)) = (&case.ir, &case.expect) else {
        return not_yet("export", "no ir or expect");
    };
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
    if let Some(t) = suite.modules.get(&case.name) {
        *d.module_table.borrow_mut() = t.clone();
    }
    // the QT4 corpus's cases with EXPath Binary, which the engine loads
    // beside them (CALL-WITH-QT4-CORPUS; cl plan-0353 G2)
    let mut sc = StaticContext { xp40: suite.xp40, expath_binary: suite.xp40, ..StaticContext::default() };
    d.xp40.set(suite.xp40);
    let context = match case.v2.as_ref() {
        None => None,
        Some(v) => match load_environment(suite, case, v, &d, &mut sc) {
            Ok(c) => c,
            Err(verdict) => return judge_loaded(verdict, expect),
        },
    };
    let plan = match compile(ir, &sc) {
        Ok(p) => p,
        Err(CompileError::NotYet { bucket, key }) => return not_yet(bucket, key),
        Err(CompileError::Static(e)) => return judge_error(&e, expect),
    };
    match plan.evaluate_in(context, &d) {
        Ok(v) => {
            if !accepts_value(expect) {
                return Verdict::Fail("expected error, got a value".into());
            }
            // the judge outside the case's quota (cl plan-0474, decision
            // 763), as the XQuery runner's judge_module
            let _ = d.meter.arm(crate::ctx::Quota::default());
            let j = Judging { serialization: None, dynx: &d };
            match satisfies(&v, expect, &sc, &j) {
                Ok(true) => Verdict::Pass,
                Ok(false) => Verdict::Fail(format!("{} vs {}", describe(expect), joined(&v).unwrap_or_else(|e| e))),
                Err(JudgeError::NotYet(b, k)) => not_yet(&b, k),
                Err(JudgeError::Raised(e)) => judge_error(&e, expect),
                Err(JudgeError::Text(t)) => Verdict::Fail(format!("judge: {t}")),
            }
        }
        Err(e) => judge_error(&e, expect),
    }
}

/// An environment that would not load: a not-yet passes through; an error
/// its params raised is judged like the expression's own.
pub(crate) fn judge_loaded(v: Result<Verdict, XdmError>, expect: &Expect) -> Verdict {
    match v {
        Ok(v) => v,
        Err(e) => judge_error(&e, expect),
    }
}

/// A compact rendering of an expectation for a failure line.
pub fn describe(e: &Expect) -> String {
    match e {
        Expect::AllOf(ps) => format!("all-of({})", ps.iter().map(describe).collect::<Vec<_>>().join(", ")),
        Expect::AnyOf(ps) => format!("any-of({})", ps.iter().map(describe).collect::<Vec<_>>().join(", ")),
        Expect::Not(ps) => format!("not({})", ps.iter().map(describe).collect::<Vec<_>>().join(", ")),
        Expect::Type(_) => "type".into(),
        Expect::Eq(v, _) => format!("eq {v}"),
        Expect::DeepEqual(v, _) => format!("deep-equal {v}"),
        Expect::Permutation(v, _) => format!("permutation {v}"),
        Expect::Assert(v, _) => format!("assert {v}"),
        Expect::Xml { value, .. } => format!("xml {}", value.chars().take(80).collect::<String>()),
        other => format!("{other:?}"),
    }
}

/// The dynamic and static context one version-2 case runs in, built from
/// its environment as the CL driver builds it (QT3-ENVIRONMENT-SPEC, and
/// Swift's `environment(for:)`): the `.` source as the context item, `$name`
/// sources and params as external variables, the namespaces, the default
/// collation and the static base URI; documents and resources found by URI
/// through the suite. Ok(context item); Err(Ok(not-yet)) for what it cannot
/// supply, named; Err(Err(e)) for an error a param raised.
pub(crate) fn load_environment<'d>(suite: &'d Suite, case: &Case, v: &crate::ir::CaseEnv, d: &Dyn<'d>, sc: &mut StaticContext) -> Result<Option<Item<'d>>, Result<Verdict, XdmError>> {
    let ny = |b: &str, k: String| Err(Ok(not_yet(b, k)));
    let _ = case;
    sc.xpath10 = v.xpath10;
    sc.xml11 = v.xml11();
    // the XML version the case's dependency chose, as the CL driver binds
    // *XML-CHARACTER-VERSION* (QT3-CASE-XML-VERSION)
    d.xml11.set(v.xml11());
    // and the default language it set (QT3-CASE-DEFAULT-LANGUAGE, cl
    // plan-0154; on the row since cl plan-0220, decision 334)
    *d.default_language.borrow_mut() = v.default_language().map(str::to_string);
    // and the run's environment variables, the export's header's (cl
    // plan-0231's "environment-variables", read since cl plan-0249), as the
    // CL driver binds FN::*ENVIRONMENT-VARIABLES* for every case
    *d.environment_variables.borrow_mut() = suite.environment_variables.clone();
    let empty = Env::default();
    let env = match &v.env {
        None => &empty,
        Some(id) => match suite.envs.get(id) {
            Some(e) => e,
            None => return ny("environment", format!("missing environment {id}")),
        },
    };
    if !env.unmodelled.is_empty() {
        return ny("environment", env.unmodelled.join(","));
    }
    // the static base URI: the environment's, else the case's default
    let base = env.static_base_uri.clone().unwrap_or_else(|| v.base.clone());
    *d.base.borrow_mut() = Some(base);
    // the URIs the environment maps, as written, and what the case's literal
    // URIs read (version 3)
    *d.declared.borrow_mut() = env.sources.iter().filter_map(|s| s.uri.clone()).chain(env.resources.iter().filter_map(|r| r.uri.clone())).collect();
    *d.reads.borrow_mut() = v.reads.clone().unwrap_or_default();
    for (p, u) in &env.namespaces {
        if !p.is_empty() {
            sc.namespaces.push((p.clone(), u.clone()));
        }
    }
    // behind the environment's, the prefixes the CL driver's XPath route
    // binds in an XQuery-only set (QT3-XPATH-ROUTE-NAMESPACES; on the row
    // since cl plan-0220, decision 344: XQuery's predeclared `xsi', `local')
    let mut namespaces = env.namespaces.clone();
    for (p, u) in v.static_namespaces.iter().flatten() {
        if !namespaces.iter().any(|(q, _)| q == p) {
            sc.namespaces.push((p.clone(), u.clone()));
            namespaces.push((p.clone(), u.clone()));
        }
    }
    *d.namespaces.borrow_mut() = namespaces;
    *d.decimal_formats.borrow_mut() = env.decimal_formats.iter().map(|f| (f.name.clone(), crate::fmtnum::DecimalFormat::with(&f.properties))).collect();
    *d.collections.borrow_mut() = env
        .collections
        .iter()
        .map(|c| (c.uri.clone(), if c.queries.is_empty() { Some(c.sources.iter().flatten().cloned().collect()) } else { None }))
        .collect();
    let collation = v.default_collation.clone().or_else(|| env.collations.iter().find(|(_, def)| *def).and_then(|(u, _)| u.clone()));
    if let Some(c) = collation {
        if c != CODEPOINT {
            if xdm::collation::parse_uri(&c).is_err() {
                return ny("collation", format!("default collation {c}"));
            }
            sc.default_collation = Some(c.clone());
            *d.default_collation.borrow_mut() = Some(c);
        }
    }
    let mut context = None;
    for s in &env.sources {
        // a source with no role is only there to be retrieved (fn:doc
        // finds it by its URI); it is not parsed unless asked for
        if s.role.as_deref().is_none_or(|r| r != "." && !r.starts_with('$')) {
            continue;
        }
        let Some(file) = &s.file else { return ny("environment", "a source file missing".into()) };
        let uri = s.uri.clone().unwrap_or_else(|| format!("{}{}", suite.virtual_root, file));
        let doc = match d.document_at(&uri, file) {
            Ok(Some(doc)) => doc,
            Ok(None) => return ny("environment", format!("source {file} not in the export")),
            Err(e) => return ny("environment", format!("a source the kernel cannot parse ({})", e.message.chars().take(60).collect::<String>())),
        };
        match s.role.as_deref() {
            Some(".") => context = Some(Item::Node(doc.root_ref())),
            Some(r) if r.starts_with('$') => {
                let name = r[1..].to_string();
                d.globals.borrow_mut().insert(name.clone(), vec![Item::Node(doc.root_ref())]);
                sc.globals.push(name);
            }
            _ => {}
        }
    }
    // params: evaluated as the CL driver evaluates them, without a context
    // item, in order
    for p in &env.params {
        let Some(ir) = &p.ir else { return ny("environment", "a param's select did not translate".into()) };
        let plan = match compile(ir, sc) {
            Ok(plan) => plan,
            Err(CompileError::NotYet { bucket, key }) => return ny(bucket, key),
            Err(CompileError::Static(e)) => return Err(Err(e)),
        };
        let value = plan.evaluate_in(None, d).map_err(Err)?;
        d.globals.borrow_mut().insert(p.name.clone(), value);
        sc.globals.push(p.name.clone());
    }
    if let Some(ci) = &env.context_item {
        let Some(ir) = ci else { return ny("environment", "the context item's select did not translate".into()) };
        let plan = match compile(ir, sc) {
            Ok(plan) => plan,
            Err(CompileError::NotYet { bucket, key }) => return ny(bucket, key),
            Err(CompileError::Static(e)) => return Err(Err(e)),
        };
        let value = plan.evaluate_in(None, d).map_err(Err)?;
        if let [one] = value.as_slice() {
            context = Some(one.clone());
        }
    }
    Ok(context)
}
