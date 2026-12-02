//! plan-0213 S1-S2 (H1): the QT3 universe evaluated from TEXT — every IR
//! the export carries (each case body's, each assertion operand's, each
//! environment select's) replaced by this parser's reading of the text
//! beside it, then planned, evaluated and judged by xpath-ir as
//! tests/universe.rs judges the export: the same ratchet, PASS floor and
//! FAIL ceiling, and every verdict the export-IR run's.
//!
//!   XPP_VERDICTS=path cargo test -p weft-xpath-parse --release --test from_text -- --nocapture
//! writes the cases whose verdict differs between the two runs.

use xpath_ir::export::Export;
use xpath_ir::ir::Case;
use xpath_ir::json::{self, Json};
use xpath_ir::judge::{run_case_in, Suite, Verdict};
use weft_xpath_parse::{statics, wire, Statics};

/// tests/universe.rs's floors, less the KNOWN cases: with the runtime XSLT
/// compiler (the `xslt' feature, xpath-ir's) every case but them passes;
/// without it fn:transform is not yet (116 fn/transform rows and
/// fn-function-lookup-766a). 22,503 and 22,386 until cl plan-0241 took the
/// six `?()' cases. Raised by two at the re-pin to cl 515dc3fd (cl
/// plan-0675): fn-unparsed-text-054 (cl plan-0597) and K-SeqExprTreat-13
/// (cl plan-0361) joined the universe, both passing here.
#[cfg(feature = "xslt")]
const PASS_FLOOR: usize = 22511;
#[cfg(not(feature = "xslt"))]
const PASS_FLOOR: usize = 22394;
/// The KNOWN cases. Until the cl b256e6c4 export (cl plan-0234) also
/// default-language-006, whose fr-CA the row did not carry (now its
/// dependencies' "default-language", cl plan-0220).
const FAIL_CEILING: usize = KNOWN.len();

/// The cases whose verdict is not the export-IR run's, and why: none since
/// cl plan-0241. Until then the six cl plan-0222 brought into the universe,
/// `?()' (a lookup of the empty parenthesized expression; QT3 Lookup-025,
/// -046, -123, -146, UnaryLookup-025, -046), which src/parser reads since
/// that plan and this parser, ported from src/parser before it, refused
/// (XPST0003) until cl plan-0241 took cl plan-0222 R1
/// (tests/departures_0222.rs). Until cl plan-0234 K-FunctionProlog-63,
/// `local:myFunction(1)' in prod/FunctionDecl, an XQuery-only set the CL
/// route reads with XQuery's predeclared prefixes, which the row did not
/// carry: read in XPath's static context `local' was unbound and the plan
/// said XPST0081; the row carries the route's prefixes now
/// ("static-namespaces", cl plan-0220), read here, and it passes
/// ([`the_route_prefixes_the_row_carries_read_the_exports_ir`]).
const KNOWN: &[&str] = &[];

fn text() -> String {
    xquery_parser::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/../xpath-ir/tests/data/qt3-universe.json")).unwrap()
}

fn suite_of(export: &Export) -> Suite {
    let mut suite = Suite::of(export).unwrap();
    let supplement = xquery_parser::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/../xpath-ir/tests/data/qt3-universe-modules.json")).unwrap();
    suite.add_modules(&json::parse(&supplement).unwrap());
    suite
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

fn set(obj: &mut Json, key: &str, value: Json) {
    if let Json::Obj(m) = obj {
        if let Some(slot) = m.iter_mut().find(|(k, _)| k == key) {
            slot.1 = value;
        }
    }
}

fn read(text: &str, st: &Statics) -> Json {
    wire(text, st).unwrap_or_else(|u| panic!("untranslatable {}: {text}", u.0))
}

/// The assertion operands that carry IR, rewritten from their text.
fn reread_operands(e: &mut Json, st: &Statics, n: &mut usize) {
    let kind = e.get("kind").and_then(Json::as_str).map(str::to_string);
    if let Some(k) = kind {
        if matches!(k.as_str(), "eq" | "deep-equal" | "permutation" | "assert") && e.get("ir").is_some_and(|j| *j != Json::Null) {
            if let Some(v) = e.get("value").and_then(Json::as_str).map(str::to_string) {
                set(e, "ir", read(&v, st));
                *n += 1;
            }
        }
    }
    if let Json::Obj(m) = e {
        if let Some((_, Json::Arr(parts))) = m.iter_mut().find(|(k, _)| k == "parts") {
            for p in parts {
                reread_operands(p, st, n);
            }
        }
    }
}

/// The export with every IR read from its text: (export, rows re-read).
fn from_text(mut export: Export) -> (Export, [usize; 3]) {
    let mut counts = [0; 3];
    let envs: std::collections::HashMap<String, Json> = export.environments.iter().cloned().collect();
    for case in export.cases.iter_mut() {
        let env = case.get("env").and_then(Json::as_str).and_then(|e| envs.get(e));
        let ns = pairs(env.and_then(|e| e.get("namespaces")));
        let default = ns.iter().find(|(p, _)| p.is_empty()).map(|(_, u)| u.clone()).unwrap_or_default();
        let mut ns: Vec<(String, String)> = ns.into_iter().filter(|(p, _)| !p.is_empty()).collect();
        // the route's prefixes in an XQuery-only set (cl plan-0220; cl plan-0234)
        ns.extend(pairs(case.get("static-namespaces")));
        let st = statics(&ns, &default);
        if case.get("ir").is_some_and(|j| *j != Json::Null) {
            let expr = case.get("expr").and_then(Json::as_str).unwrap().to_string();
            set(case, "ir", read(&expr, &st));
            counts[0] += 1;
        }
        if let Json::Obj(m) = case {
            if let Some((_, e)) = m.iter_mut().find(|(k, _)| k == "expect") {
                reread_operands(e, &st, &mut counts[1]);
            }
        }
    }
    for (_, e) in export.environments.iter_mut() {
        let ns: Vec<(String, String)> = pairs(e.get("namespaces")).into_iter().filter(|(p, _)| !p.is_empty()).collect();
        let st = statics(&ns, "");
        if let Json::Obj(m) = e {
            for (k, v) in m.iter_mut() {
                let mut one = |x: &mut Json| {
                    if x.get("ir").is_some_and(|j| *j != Json::Null) {
                        if let Some(sel) = x.get("select").and_then(Json::as_str).map(str::to_string) {
                            set(x, "ir", read(&sel, &st));
                            counts[2] += 1;
                        }
                    }
                };
                match (k.as_str(), v) {
                    ("params", Json::Arr(ps)) => ps.iter_mut().for_each(&mut one),
                    ("context-item", x) => one(x),
                    _ => {}
                }
            }
        }
    }
    (export, counts)
}

fn verdicts(suite: &Suite, cases: &[Json]) -> Vec<(String, Verdict)> {
    cases
        .iter()
        .map(|j| {
            let name = j.get("name").and_then(Json::as_str).unwrap_or("?").to_string();
            let v = match Case::decode(j) {
                Ok(c) => std::panic::catch_unwind(|| run_case_in(suite, &c)).unwrap_or_else(|_| Verdict::Fail("panic".into())),
                Err(e) => Verdict::NotYet { bucket: "decode".into(), key: format!("{e:?}") },
            };
            (name, v)
        })
        .collect()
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

fn tally(v: &[(String, Verdict)]) -> (usize, usize, usize) {
    let pass = v.iter().filter(|(_, v)| *v == Verdict::Pass).count();
    let fail = v.iter().filter(|(_, v)| matches!(v, Verdict::Fail(_))).count();
    (pass, fail, v.len() - pass - fail)
}

#[test]
fn the_universe_from_text_holds_the_ratchet() {
    std::panic::set_hook(Box::new(|_| {}));
    let text = text();
    let export = Export::parse(&text).unwrap();
    let (reread, counts) = xquery_parser::on_stack(64 << 20, || from_text(Export::parse(&text).unwrap())).unwrap();
    assert_eq!(counts, universe_rows(), "every IR re-read from its text");
    let ours = verdicts(&suite_of(&reread), &reread.cases);
    let theirs = verdicts(&suite_of(&export), &export.cases);
    let (p, f, n) = tally(&ours);
    let (tp, tf, tn) = tally(&theirs);
    println!("\n==== plan-0213 from text: {} cases: pass {p}, fail {f}, not yet {n}; from the export's IR: pass {tp}, fail {tf}, not yet {tn}", ours.len());
    let moved: Vec<String> = ours.iter().zip(&theirs).filter(|((_, a), (_, b))| a != b).map(|((name, a), (_, b))| format!("{name}\t{a:?}\t{b:?}")).collect();
    if let Ok(path) = std::env::var("XPP_VERDICTS") {
        std::fs::write(path, moved.join("\n")).unwrap();
    }
    assert!(p >= PASS_FLOOR, "PASS {p} fell below the floor {PASS_FLOOR}");
    assert!(f <= FAIL_CEILING, "FAIL {f} rose above the ceiling {FAIL_CEILING}");
    let unknown: Vec<&String> = moved.iter().filter(|m| !KNOWN.iter().any(|k| m.starts_with(&format!("{k}\t")))).collect();
    assert!(unknown.is_empty(), "{} verdicts moved: {:?}", unknown.len(), &unknown[..unknown.len().min(10)]);
    assert_eq!(moved.len(), KNOWN.len(), "the known cases moved: {moved:?}");
}

/// K-FunctionProlog-63 read in the static context its row carries (XPath's
/// prefixes and its "static-namespaces", the route's `xsi' and `local'; cl
/// plan-0220): its IR is the export's and it passes; in XPath's alone
/// `local' is unbound and it fails (XPST0081 where the case wants
/// XPST0017) — so the move at cl plan-0234 is the static context's, not
/// the parse's.
#[test]
fn the_route_prefixes_the_row_carries_read_the_exports_ir() {
    let text = text();
    let export = Export::parse(&text).unwrap();
    let suite = suite_of(&export);
    let j = export.cases.iter().find(|j| j.get("name").and_then(Json::as_str) == Some("K-FunctionProlog-63")).unwrap().clone();
    let expr = j.get("expr").and_then(Json::as_str).unwrap().to_string();
    let carried = pairs(j.get("static-namespaces"));
    assert_eq!(carried.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["xsi", "local"]);
    let mut xpath = j.clone();
    set(&mut xpath, "ir", read(&expr, &statics(&[], "")));
    let mut routed = j.clone();
    set(&mut routed, "ir", read(&expr, &statics(&carried, "")));
    assert_eq!(routed.to_text(), j.to_text(), "the row's static context gives the export's IR");
    assert!(matches!(run_case_in(&suite, &Case::decode(&xpath).unwrap()), Verdict::Fail(_)));
    assert_eq!(run_case_in(&suite, &Case::decode(&routed).unwrap()), Verdict::Pass);
}
