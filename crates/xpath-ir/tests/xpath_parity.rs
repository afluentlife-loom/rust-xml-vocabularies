//! plan-0030 S4 (H2): the generated parser in XPath mode, node by node:
//! every case body, assertion operand and environment select of the
//! universe (tests/data/qt3-universe.json); and plan-0027's h1-rows.tsv
//! (tests/data/plan-0027-h1-rows.tsv), the expressions the CL XPath parser
//! and XQuery reader do not read alike, as the XPath mode's own tests.
//!
//! THE TARGET (plan-0039 S0, David 2026-10-29): qt3-xpath-oracle.json,
//! the universe read by the CL XPath mode (plan-0035), no longer the CL
//! XPath parser's IR the universe carries. The two agree on every row but
//! MapConstructor-025, where QT3 accepts either reading; the port keeps
//! src/parser's (XPST0003), so it is this target's one known difference.

use std::collections::HashMap;
use weft_xpath_ir::json::{self, Json};
use weft_xpath_ir::parse::parity::{xpath_json, xpath_rows, xpath_rows_against, Outcome};
use weft_xpath_ir::parse::peg::Mode;
use weft_xpath_ir::parse::write::{Statics, IMPLICIT_NAMESPACES};
use weft_xpath_ir::parse::{read, ReadOptions};

/// The universe's expressions the XPath mode reads to the oracle's IR: of
/// 28,003 at plan-0039 S0, 28,001; of 28,011 at the cl b256e6c4 export (cl
/// plan-0234: the six Lookup rows cl plan-0222 brought in, and
/// K-FunctionProlog-63 read in its row's static context), 28,010. A ratchet.
const SAME_FLOOR: usize = 28_010;

/// The one that is not, and why. MapConstructor-025: `map{$m?a:true()}',
/// which the oracle reads as a lookup `$m?a' then `:' and src/parser
/// refuses (XPST0003); QT3 accepts either, and the port reads as src/parser
/// does (David, 2026-10-29). Until cl plan-0234 K-FunctionProlog-63 too:
/// its set is XQuery-only, so the CL side gave it XQuery's predeclared
/// prefixes (QT3-XPATH-ROUTE-NAMESPACES) and `local' is bound there, which
/// the row did not carry; it does now ("static-namespaces", cl plan-0220).
const KNOWN: &[&str] = &["MapConstructor-025"];

/// src/parser's IR as the universe carries it: the target until plan-0039
/// S0, still the one plan-0030's ratchet held; every row since cl plan-0234.
const UNIVERSE_SAME_FLOOR: usize = 28_011;

fn universe() -> Json {
    json::parse(&xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/qt3-universe.json")).unwrap()).unwrap()
}

fn oracle() -> Json {
    json::parse(&xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/qt3-xpath-oracle.json")).unwrap()).unwrap()
}

#[test]
fn the_universe_reads_in_xpath_mode_to_the_oracles_ir() {
    let o = oracle();
    // the oracle's own parity line against src/parser's IR (plan-0035)
    let parity = o.get("parity").unwrap();
    let n = |k: &str| match parity.get(k) {
        Some(Json::Num(t)) => t.parse::<usize>().unwrap(),
        other => panic!("parity {k}: {other:?}"),
    };
    // its counts are the file's own (cl plan-0219, decision 332); what is
    // pinned is the agreement: every operand and select the same, and of
    // the bodies all but the one the parity line names, MapConstructor-025
    let differ: Vec<&str> = parity.get("differ").and_then(Json::as_arr).unwrap_or(&[]).iter().filter_map(Json::as_str).collect();
    assert_eq!(differ, ["prod/MapConstructor/MapConstructor-025"]);
    assert_eq!((n("cases-same"), n("operands-same"), n("selects-same")), (n("cases") - 1, n("operands"), n("selects")));
    let rows = xpath_rows_against(&universe(), &o);
    assert_eq!(rows.len(), n("cases") + n("operands") + n("selects"));
    let same = rows.iter().filter(|r| matches!(r.outcome, Outcome::Same)).count();
    let other: Vec<String> = rows.iter().filter(|r| !matches!(r.outcome, Outcome::Same) && !KNOWN.contains(&r.name.as_str())).map(|r| format!("{} {} {}: {}", r.kind, r.name, r.outcome.label(), r.outcome.detail())).collect();
    assert!(other.is_empty(), "{other:#?}");
    assert!(same >= SAME_FLOOR, "{same} same, floor {SAME_FLOOR}");
}

#[test]
fn the_universe_still_reads_to_the_xpath_parsers_ir() {
    let rows = xpath_rows(&universe());
    let same = rows.iter().filter(|r| matches!(r.outcome, Outcome::Same)).count();
    let other: Vec<String> = rows.iter().filter(|r| !matches!(r.outcome, Outcome::Same)).map(|r| format!("{} {} {}", r.kind, r.name, r.outcome.label())).collect();
    assert!(other.is_empty(), "{other:#?}");
    assert!(same >= UNIVERSE_SAME_FLOOR, "{same} same, floor {UNIVERSE_SAME_FLOOR}");
}

fn statics(doc: &Json, case: &Json) -> Statics {
    let env = case.get("env").and_then(Json::as_str).and_then(|e| doc.get("environments").and_then(|es| es.get(e)));
    let mut ns: Vec<(String, String)> = Vec::new();
    let mut default = String::new();
    for p in env.and_then(|e| e.get("namespaces")).and_then(Json::as_arr).unwrap_or(&[]) {
        if let Some([Json::Str(a), Json::Str(b)]) = p.as_arr() {
            if a.is_empty() {
                default = b.clone();
            } else {
                ns.push((a.clone(), b.clone()));
            }
        }
    }
    // the route's prefixes in an XQuery-only set (cl plan-0220, cl plan-0234)
    for p in case.get("static-namespaces").and_then(Json::as_arr).unwrap_or(&[]) {
        if let Some([Json::Str(a), Json::Str(b)]) = p.as_arr() {
            ns.push((a.clone(), b.clone()));
        }
    }
    ns.extend(IMPLICIT_NAMESPACES.iter().map(|(a, b)| (a.to_string(), b.to_string())));
    Statics { namespaces: ns, default_element_namespace: default }
}

#[test]
fn the_plan_0027_rows_read_the_xpath_way() {
    let doc = universe();
    let o = oracle();
    let key = |c: &Json| (c.get("set").and_then(Json::as_str).unwrap().to_string(), c.get("name").and_then(Json::as_str).unwrap().to_string());
    let cases: HashMap<(String, String), &Json> = doc.get("cases").and_then(Json::as_arr).unwrap().iter().map(|c| (key(c), c)).collect();
    // the target: the oracle's IR for the body and the operands (plan-0039 S0)
    let targets: HashMap<(String, String), &Json> = o.get("cases").and_then(Json::as_arr).unwrap().iter().map(|c| (key(c), c)).collect();
    let rows = xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/plan-0027-h1-rows.tsv")).unwrap();
    let mut by_class: HashMap<String, (usize, usize, usize)> = HashMap::new();
    let mut bad = Vec::new();
    for line in rows.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        let (verdict, class, kind, set, name) = (f[0], f[1], f[2], f[3], f[4]);
        let case = cases[&(set.to_string(), name.to_string())];
        let target = targets[&(set.to_string(), name.to_string())];
        let st = statics(&doc, case);
        let xml11 = case.get("dependencies").and_then(|d| d.get("xml-version")).and_then(Json::as_str) == Some("1.1");
        let exprs: Vec<(String, Json)> = if kind == "expr" {
            vec![(case.get("expr").and_then(Json::as_str).unwrap().to_string(), target.get("ir").unwrap().clone())]
        } else {
            target.get("operands").and_then(Json::as_arr).unwrap().iter().map(|e| (e.get("text").and_then(Json::as_str).unwrap().to_string(), e.get("ir").unwrap().clone())).collect()
        };
        let entry = by_class.entry(class.to_string()).or_default();
        entry.0 += 1;
        // XPath mode: the XPath parser's IR (each operand of an operand row)
        let xpath_same = exprs.iter().all(|(t, ir)| xpath_json(t, xml11, &st).ok().as_ref() == Some(ir));
        if xpath_same {
            entry.1 += 1;
        } else {
            bad.push(format!("{verdict} {class} {kind} {name}"));
        }
        // XQuery mode reads at least one of them otherwise: the switch matters
        let xquery_differs = exprs.iter().any(|(t, ir)| match read(t, ReadOptions { mode: Mode::XQuery, xml11, v40: false, update: false }) {
            Err(_) => ir.get("h").and_then(Json::as_str) != Some("static-error"),
            Ok((x, _)) => st.ir(&x).ok().as_ref() != Some(ir),
        });
        if xquery_differs {
            entry.2 += 1;
        }
    }
    // against the oracle, the one row whose reading QT3 leaves open: the
    // port refuses it as src/parser does (KNOWN)
    assert_eq!(bad, vec!["refused-by-xpath (a) language expr MapConstructor-025".to_string()], "{bad:#?}");
    // (a) language: 117 expressions and 5 operand rows, every one read the
    // XPath way but MapConstructor-025, and every one read otherwise in
    // XQuery mode but that one, which XQuery mode reads as the oracle does
    assert_eq!(by_class["(a) language"], (122, 121, 121));
    // (b) both refuse (XPST0003): refused here too, in either mode
    assert_eq!(by_class["(b) agreement"], (412, 412, 0));
    // (c) representation: $fn:x and $xs:a resolve alike on the wire
    assert_eq!(by_class["(c) representation"].1, 11);
    // (d) `10div 3' &c.: XPST0003 in XPath mode as the XPath parser says, and
    // in XQuery mode too (A.2.2), where the CL reader read them
    assert_eq!(by_class["(d) reader defect"], (3, 3, 0));
}
