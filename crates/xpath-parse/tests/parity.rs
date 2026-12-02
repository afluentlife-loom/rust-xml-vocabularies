//! plan-0213 S1 (H1): the hand-written parser against the Lisp parser's
//! IR, row by row, byte-equal on the wire — every case body, every
//! assertion operand that carries IR and every environment select of the
//! universe (tests/data/qt3-universe.json, src/parser's IR), the hand file
//! (qt3-cases.json), and the CL XPath MODE's reading
//! (qt3-xpath-oracle.json, plan-0035). The rows and their static contexts
//! are xpath-ir's parity run's (src/parse/parity.rs), with this parser in
//! place of the generated one.
//!
//!   XPP_ROWS=path cargo test -p weft-xpath-parse --release --test parity -- --nocapture
//! writes every row that is not the same, with its first difference.

use std::collections::HashMap;
use xpath_ir::json::{self, Json};
use xpath_ir::parse::parity::first_difference;
use weft_xpath_parse::{statics, wire, Statics};

fn data(name: &str) -> Json {
    let path = format!("{}/../xpath-ir/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    json::parse(&xquery_parser::host::read_text(path).unwrap()).unwrap()
}

/// The universe's rows as the export counts them: the oracle's parity line
/// (cl's WRITE-ORACLE against qt3-universe.json) — bodies, assertion
/// operands, environment selects — so a re-export moves no number here and
/// the frozen inputs stay the tripwire (cl plan-0219, decision 332).
fn universe_rows() -> [usize; 3] {
    let path = format!("{}/../xpath-ir/tests/data/qt3-xpath-oracle.json", env!("CARGO_MANIFEST_DIR"));
    let oracle = json::parse(&xquery_parser::host::read_text(path).unwrap()).unwrap();
    let parity = oracle.get("parity").expect("the oracle's parity line");
    let n = |k: &str| match parity.get(k) {
        Some(Json::Num(t)) => t.parse::<usize>().unwrap(),
        other => panic!("parity {k}: {other:?}"),
    };
    [n("cases"), n("operands"), n("selects")]
}

fn s(j: &Json, k: &str) -> String {
    j.get(k).and_then(Json::as_str).unwrap_or("").to_string()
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

/// The universe case's static context: its environment's namespaces, ""
/// the default element namespace, then the route's in an XQuery-only set
/// (the row's "static-namespaces", cl plan-0220; cl plan-0234), then
/// XPath's predeclared prefixes.
fn case_statics(doc: &Json, case: &Json) -> Statics {
    let env = case.get("env").and_then(Json::as_str).and_then(|e| doc.get("environments").and_then(|es| es.get(e)));
    let ns = pairs(env.and_then(|e| e.get("namespaces")));
    let default = ns.iter().find(|(p, _)| p.is_empty()).map(|(_, u)| u.clone()).unwrap_or_default();
    let mut ns: Vec<(String, String)> = ns.into_iter().filter(|(p, _)| !p.is_empty()).collect();
    ns.extend(pairs(case.get("static-namespaces")));
    statics(&ns, &default)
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

/// One expression: its kind, case, text and the oracle's IR.
pub struct Row {
    pub kind: &'static str,
    pub name: String,
    pub text: String,
    pub outcome: Result<(), String>,
}

fn compare(text: &str, st: &Statics, theirs: &Json) -> Result<(), String> {
    match wire(text, st) {
        Err(u) => Err(format!("untranslatable {}", u.0)),
        Ok(ours) => match first_difference("ir", &ours, theirs) {
            None => Ok(()),
            Some(d) => Err(d),
        },
    }
}

/// Every expression of an XPath export against TARGET (the export's own IR
/// when None, else the oracle file's by case, position and environment).
fn rows(doc: &Json, target: Option<&Json>) -> Vec<Row> {
    let oracle_cases: HashMap<(String, String), &Json> = target.and_then(|o| o.get("cases")).and_then(Json::as_arr).unwrap_or(&[]).iter().map(|c| ((s(c, "set"), s(c, "name")), c)).collect();
    let nth = |list: Option<&Json>, i: usize, text: &str| -> Option<Json> {
        let e = list?.as_arr()?.get(i)?;
        (e.get("text").and_then(Json::as_str) == Some(text)).then(|| e.get("ir").cloned()).flatten().filter(|j| *j != Json::Null)
    };
    let mut out = Vec::new();
    let mut seen_env = std::collections::HashSet::new();
    for case in doc.get("cases").and_then(Json::as_arr).unwrap_or(&[]) {
        let st = case_statics(doc, case);
        let name = s(case, "name");
        let oc = target.map(|_| oracle_cases.get(&(s(case, "set"), name.clone())).copied());
        let body = match oc {
            None => case.get("ir").cloned(),
            Some(c) => c.and_then(|c| c.get("ir")).cloned(),
        };
        let text = s(case, "expr");
        if let Some(ir) = body.filter(|j| *j != Json::Null) {
            out.push(Row { kind: "body", name: name.clone(), outcome: compare(&text, &st, &ir), text });
        }
        let mut acc = Vec::new();
        if let Some(e) = case.get("expect") {
            operands(e, &mut acc);
        }
        for (i, o) in acc.into_iter().enumerate() {
            let text = s(o, "value");
            let ir = match oc {
                None => o.get("ir").cloned(),
                Some(c) => nth(c.and_then(|c| c.get("operands")), i, &text),
            };
            if let Some(ir) = ir.filter(|j| *j != Json::Null) {
                out.push(Row { kind: "operand", name: name.clone(), outcome: compare(&text, &st, &ir), text });
            }
        }
        if let Some(env) = case.get("env").and_then(Json::as_str) {
            if seen_env.insert(env.to_string()) {
                let e = doc.get("environments").and_then(|es| es.get(env)).cloned().unwrap_or(Json::Null);
                let ns: Vec<(String, String)> = pairs(e.get("namespaces")).into_iter().filter(|(p, _)| !p.is_empty()).collect();
                let est = statics(&ns, "");
                let mut selects: Vec<(String, Json)> = Vec::new();
                for prm in e.get("params").and_then(Json::as_arr).unwrap_or(&[]) {
                    if let (Some(sel), Some(ir)) = (prm.get("select").and_then(Json::as_str), prm.get("ir")) {
                        if *ir != Json::Null {
                            selects.push((sel.to_string(), ir.clone()));
                        }
                    }
                }
                if let Some(ci) = e.get("context-item") {
                    if let (Some(sel), Some(ir)) = (ci.get("select").and_then(Json::as_str), ci.get("ir")) {
                        if *ir != Json::Null {
                            selects.push((sel.to_string(), ir.clone()));
                        }
                    }
                }
                for (i, (sel, ir)) in selects.into_iter().enumerate() {
                    let ir = match target {
                        None => Some(ir),
                        Some(o) => nth(o.get("environments").and_then(|es| es.get(env)), i, &sel),
                    };
                    if let Some(ir) = ir {
                        out.push(Row { kind: "select", name: env.to_string(), outcome: compare(&sel, &est, &ir), text: sel });
                    }
                }
            }
        }
    }
    out
}

fn report(label: &str, rows: &[Row]) -> usize {
    let same = rows.iter().filter(|r| r.outcome.is_ok()).count();
    let by = |k: &str| (rows.iter().filter(|r| r.kind == k).count(), rows.iter().filter(|r| r.kind == k && r.outcome.is_ok()).count());
    println!("==== {label}: {} rows, {same} same, {} differ; bodies {:?}, operands {:?}, selects {:?} (rows, same)", rows.len(), rows.len() - same, by("body"), by("operand"), by("select"));
    if let Ok(path) = std::env::var("XPP_ROWS") {
        let mut t = String::new();
        for r in rows.iter().filter(|r| r.outcome.is_err()) {
            t.push_str(&format!("{label}\t{}\t{}\t{}\t{}\n", r.kind, r.name, r.text.replace(['\n', '\t'], " "), r.outcome.as_ref().unwrap_err().replace(['\n', '\t'], " ")));
        }
        let mut old = xquery_parser::host::read_text(&path).unwrap_or_default();
        old.push_str(&t);
        std::fs::write(&path, old).unwrap();
    }
    same
}

/// Run F on a thread with a parser-sized stack (the tests' own 2 MB is a
/// debug build's limit, not this parser's: grammar::MAX_DEPTH bounds it).
fn big<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    xquery_parser::on_stack(64 << 20, f).unwrap()
}

/// The rows that are not the same, and why. MapConstructor-025, against
/// the XPath mode only (xpath-ir's xpath_parity.rs KNOWN): `map{$m?a:
/// true()}', which src/parser refuses (XPST0003) and the XPath mode reads
/// as the lookup `$m?a' then `:'; QT3 accepts either, and this parser
/// reads as src/parser does. The six cl plan-0222 brought into the
/// universe (cl b256e6c4; cl plan-0234), `?()' the lookup of an empty
/// parenthesized expression (its B4), left this list at cl plan-0241,
/// which took cl plan-0222 R1 into this parser (tests/departures_0222.rs).
/// K-FunctionProlog-63 left it at cl plan-0234: its row carries the
/// route's `local' now ("static-namespaces", cl plan-0220).
const KNOWN: &[&str] = &["MapConstructor-025"];

/// The universe against its own IR, src/parser's: 28,002 of 28,003 at
/// plan-0213 S1; 28,005 of 28,011 at the cl b256e6c4 export (all but
/// cl plan-0222's six); every row since cl plan-0241. A ratchet.
const UNIVERSE_SAME_FLOOR: usize = 28_011;
/// The hand file: every body and operand, 4,727.
const HAND_SAME_FLOOR: usize = 4_727;
/// The universe against the CL XPath mode's reading: 28,001; 28,004 of
/// 28,011 at cl b256e6c4 (all but MapConstructor-025 and the six); 28,010
/// since cl plan-0241 (all but MapConstructor-025).
const ORACLE_SAME_FLOOR: usize = 28_010;

fn unknown(rows: &[Row]) -> Vec<String> {
    rows.iter().filter(|r| r.outcome.is_err() && !KNOWN.contains(&r.name.as_str())).map(|r| format!("{} {} {:?}: {}", r.kind, r.name, r.text, r.outcome.as_ref().unwrap_err())).collect()
}

#[test]
fn the_universe_reads_to_the_lisp_parsers_ir() {
    let doc = data("qt3-universe.json");
    let r = big(|| rows(&doc, None));
    assert_eq!(r.len(), universe_rows().iter().sum::<usize>());
    let same = report("universe", &r);
    assert!(unknown(&r).is_empty(), "{:#?}", unknown(&r));
    assert!(same >= UNIVERSE_SAME_FLOOR, "{same} same, floor {UNIVERSE_SAME_FLOOR}");
}

#[test]
fn the_hand_file_reads_to_the_lisp_parsers_ir() {
    let doc = data("qt3-cases.json");
    let r = big(|| rows(&doc, None));
    let same = report("hand", &r);
    assert!(unknown(&r).is_empty(), "{:#?}", unknown(&r));
    assert!(same >= HAND_SAME_FLOOR, "{same} same, floor {HAND_SAME_FLOOR}");
}

#[test]
fn the_universe_reads_to_the_xpath_modes_ir() {
    let doc = data("qt3-universe.json");
    let oracle = data("qt3-xpath-oracle.json");
    let r = big(|| rows(&doc, Some(&oracle)));
    let same = report("oracle", &r);
    assert!(unknown(&r).is_empty(), "{:#?}", unknown(&r));
    assert!(same >= ORACLE_SAME_FLOOR, "{same} same, floor {ORACLE_SAME_FLOOR}");
}
