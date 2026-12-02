//! plan-0018 S1-S3: the version-2 export — the QT3 universe the CL engine
//! passes, 22502 cases with their environments — decoded, re-encoded byte
//! for byte, and judged; every case in exactly one of pass, fail, not yet.
//! A ratchet, not a target: PASS may not fall below the floor, FAIL may not
//! rise above the ceiling, both recorded at the last drain.
//!
//!   RIR_FAILURES=1 cargo test -p weft-xpath-ir --test universe -- --nocapture
//! prints every failure; RIR_NOTYET=1 every not-yet key.

use std::collections::BTreeMap;
use weft_xpath_ir::export::Export;
use weft_xpath_ir::ir::{Case, Expect, Ir};
use weft_xpath_ir::json::{self, Json};
use weft_xpath_ir::judge::{run_case_in, Suite, Verdict};

/// With the runtime XSLT compiler (the `xslt' feature, plan-0039 S4) every
/// case passes; without it fn:transform is not yet (116 fn/transform rows
/// and fn-function-lookup-766a). Raised by two at the re-pin to cl 515dc3fd (cl
/// plan-0675): fn-unparsed-text-054 (cl plan-0597) and K-SeqExprTreat-13
/// (cl plan-0361) joined the universe, both passing here.
#[cfg(feature = "xslt")]
const PASS_FLOOR: usize = 22511;
#[cfg(not(feature = "xslt"))]
const PASS_FLOOR: usize = 22394;
/// The cases the export cannot run as cl runs them, by name: none since the
/// cl b256e6c4 export (cl plan-0234). From cl 1e0ae908's export (cl
/// plan-0219) until then default-language-006, whose fr-CA the cl driver
/// sets (cl plan-0154) and the row did not carry, so this port answered
/// `en'; its dependencies carry "default-language" now (cl plan-0220,
/// decision 334), read by judge::load_environment.
const KNOWN_FAILING: &[&str] = &[];
const FAIL_CEILING: usize = KNOWN_FAILING.len();

/// The counts the export files declare: the universe's cases as the
/// oracle's parity line counts them (cl's WRITE-ORACLE, a second writer),
/// its environments and documents, and the supplement's module tables and
/// files with the documents (cl plan-0219, decision 332).
struct Declared {
    cases: usize,
    environments: usize,
    documents: usize,
    modules: usize,
    all_files: usize,
}

impl Declared {
    fn of(universe: &str) -> Declared {
        let data = |f: &str| xdm::host::read_text(format!("{}/tests/data/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_else(|e| panic!("{f}: {e}"));
        let keys = |j: &Json, k: &str| -> Vec<String> {
            match j.get(k) {
                Some(Json::Obj(m)) => m.iter().map(|(k, _)| k.clone()).collect(),
                other => panic!("{k}: {other:?}"),
            }
        };
        let oracle = json::parse(&data("qt3-xpath-oracle.json")).unwrap();
        let parity = oracle.get("parity").expect("the oracle's parity line");
        assert_eq!(parity.get("against").and_then(Json::as_str), Some("qt3-universe.json"));
        let cases = match parity.get("cases") {
            Some(Json::Num(n)) => n.parse().unwrap(),
            other => panic!("parity cases: {other:?}"),
        };
        let u = json::parse(universe).unwrap();
        let supplement = json::parse(&data("qt3-universe-modules.json")).unwrap();
        let documents = keys(&u, "documents");
        let mut all: std::collections::BTreeSet<String> = documents.iter().cloned().collect();
        all.extend(keys(&supplement, "files"));
        Declared { cases, environments: keys(&u, "environments").len(), documents: documents.len(), modules: keys(&supplement, "cases").len(), all_files: all.len() }
    }
}

fn text() -> String {
    xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/qt3-universe.json")).expect("the universe export")
}

/// The export's suite with its supplement (plan-0034 S1: the cases' module
/// tables and the module files, tools/emit-universe-modules.py).
fn suite_of(export: &Export) -> Suite {
    let mut suite = Suite::of(export).unwrap();
    let supplement = xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/qt3-universe-modules.json")).expect("the universe's module supplement");
    suite.add_modules(&json::parse(&supplement).expect("the supplement is JSON"));
    suite
}

#[derive(Default, Debug)]
struct Tally {
    pass: usize,
    fail: usize,
    not_yet: usize,
    failures: Vec<String>,
    buckets: BTreeMap<(String, String), usize>,
    by_set: BTreeMap<String, [usize; 4]>,
}

impl Tally {
    fn accounted(&self) -> usize {
        self.pass + self.fail + self.not_yet
    }
}

/// Every case judged and counted once; SKIP names a case left uncounted
/// (the falsification of the parity check).
fn tally(suite: &Suite, cases: &[Json], skip: Option<&str>) -> Tally {
    let mut t = Tally::default();
    for j in cases {
        let name = j.get("name").and_then(Json::as_str).unwrap_or("?").to_string();
        if Some(name.as_str()) == skip {
            continue;
        }
        let set = j.get("set").and_then(Json::as_str).unwrap_or("?").to_string();
        let v = match Case::decode(j) {
            Ok(c) => std::panic::catch_unwind(|| run_case_in(suite, &c)).unwrap_or_else(|p| {
                let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                Verdict::Fail(format!("panic: {msg}"))
            }),
            Err(e) => Verdict::NotYet { bucket: "decode".into(), key: format!("{e:?}") },
        };
        let row = t.by_set.entry(set).or_default();
        row[0] += 1;
        match v {
            Verdict::Pass => {
                t.pass += 1;
                row[1] += 1;
            }
            Verdict::Fail(why) => {
                t.fail += 1;
                row[2] += 1;
                t.failures.push(format!("{name}: {why}"));
            }
            Verdict::NotYet { bucket, key } => {
                t.not_yet += 1;
                row[3] += 1;
                *t.buckets.entry((bucket, key)).or_default() += 1;
            }
        }
    }
    t
}

#[test]
fn the_universe_round_trips_byte_for_byte() {
    let text = text();
    let export = Export::parse(&text).unwrap();
    // version 3 (plan-0021): version 2 and a case's dependencies and reads
    assert_eq!(export.version, 3);
    // the counts are the export's own (cl plan-0219, decision 332): the
    // case count the exporter wrote in the oracle's parity line against
    // this file, the environments, documents and module tables those the
    // files declare — so a re-export moves no number here, and the frozen
    // inputs (tests/frozen_inputs.rs) stay the tripwire that it moved
    let declared = Declared::of(&text);
    assert_eq!(export.cases.len(), declared.cases);
    let mut back = Vec::with_capacity(export.cases.len());
    let mut differ = Vec::new();
    for j in &export.cases {
        let c = Case::decode(j).unwrap_or_else(|e| panic!("{e:?} in {}", j.to_text().chars().take(200).collect::<String>()));
        let e = c.encode();
        if e.to_text() != j.to_text() {
            differ.push(c.name.clone());
        }
        back.push(e);
    }
    assert!(differ.is_empty(), "re-encoded differently: {:?}", &differ[..differ.len().min(10)]);
    assert_eq!(export.encode(&back), text, "the re-encoded universe differs from the file");
    // every environment decodes, every document is base64 of something
    let suite = Suite::of(&export).unwrap();
    assert_eq!((suite.envs.len(), suite.files.len()), (declared.environments, declared.documents));
    // the supplement: its cases' module tables, and its files beside the
    // export's (one, module1-lib.xq, in both)
    let suite = suite_of(&export);
    assert_eq!((suite.modules.len(), suite.files.len()), (declared.modules, declared.all_files));
    // the version-3 keys decoded, and only where the exporter wrote them
    let decoded: Vec<Case> = export.cases.iter().map(|j| Case::decode(j).unwrap()).collect();
    let with = |f: &dyn Fn(&weft_xpath_ir::ir::CaseEnv) -> bool| decoded.iter().filter(|c| c.v2.as_ref().is_some_and(f)).count();
    let written = |key: &str| export.cases.iter().filter(|j| j.get(key).is_some()).count();
    assert_eq!(with(&|v| v.dependencies.is_some()), written("dependencies"));
    assert_eq!(with(&|v| v.xml11()), export.cases.iter().filter(|j| j.get("dependencies").and_then(|d| d.get("xml-version")).and_then(Json::as_str) == Some("1.1")).count());
    assert_eq!(with(&|v| v.reads.is_some()), written("reads"));
}

/// Version 3's `reads` decide, and nothing else does (plan-0021): with its
/// reads, a case passes on a file the corpus lacks (fn-doc-3's FODC0002,
/// K2-SeqDocFunc-7's backslashes) or a directory's files (collection-010);
/// with them taken away, the same case is never a pass — the missing file
/// is again one the export may have left out (not yet), the directory no
/// collection at all (FAIL).
#[test]
fn reads_decide_absence_and_directories() {
    std::panic::set_hook(Box::new(|_| {}));
    let export = Export::parse(&text()).unwrap();
    let suite = suite_of(&export);
    let case = |name: &str| export.cases.iter().filter_map(|j| Case::decode(j).ok()).find(|c| c.name == name).unwrap();
    for name in ["fn-doc-3", "K2-SeqDocFunc-7", "K2-SeqDocFunc-8", "collection-010"] {
        let c = case(name);
        assert_eq!(run_case_in(&suite, &c), Verdict::Pass, "{name} with its reads");
        let mut without = c.clone();
        without.v2.as_mut().unwrap().reads = None;
        let v = run_case_in(&suite, &without);
        assert!(v != Verdict::Pass, "{name} without its reads: {v:?}");
        if name == "collection-010" {
            assert!(matches!(v, Verdict::Fail(_)), "{name}: {v:?}");
        } else {
            assert!(matches!(&v, Verdict::NotYet { bucket, .. } if bucket == "environment"), "{name}: {v:?}");
        }
    }
}

/// An unknown case key is passed by in its place, never a decode error (cl
/// plan-0234, decision 373; until then a closed set, so a misspelt `reads'
/// failed to decode): `readz' is kept as a member this reader does not know,
/// the row re-encodes byte for byte, and its reads are none.
#[test]
fn an_unknown_case_key_is_passed_by() {
    let text = text();
    let export = Export::parse(&text).unwrap();
    let j = export.cases.iter().find(|j| j.get("reads").is_some()).unwrap();
    let mangled = json::parse(&j.to_text().replace("\"reads\":", "\"readz\":")).unwrap();
    assert!(Case::decode(j).unwrap().v2.unwrap().reads.is_some());
    let case = Case::decode(&mangled).expect("an unknown key is passed by");
    let v = case.v2.as_ref().unwrap();
    assert!(v.reads.is_none());
    assert_eq!(v.other.iter().map(|(_, k, _)| k.as_str()).collect::<Vec<_>>(), ["readz"]);
    assert_eq!(case.encode().to_text(), mangled.to_text());
}

#[test]
fn the_universe_differential() {
    std::panic::set_hook(Box::new(|_| {}));
    let export = Export::parse(&text()).unwrap();
    let suite = suite_of(&export);
    let t = tally(&suite, &export.cases, None);
    // PARITY: every case in exactly one of the three
    assert_eq!(t.accounted(), export.cases.len(), "parity");
    let n = export.cases.len();
    println!("\n==== plan-0018 universe: {n} cases: pass {} ({:.1}%), fail {} ({:.1}%), not yet {} ({:.1}%)", t.pass, pct(t.pass, n), t.fail, pct(t.fail, n), t.not_yet, pct(t.not_yet, n));
    let mut ranked: Vec<_> = t.buckets.iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let show = if std::env::var("RIR_NOTYET").is_ok() { ranked.len() } else { 25 };
    for ((b, k), c) in ranked.iter().take(show) {
        println!("  {c:>5}  {b}: {k}");
    }
    let shown = if std::env::var("RIR_FAILURES").is_ok() { t.failures.len() } else { 12 };
    for f in t.failures.iter().take(shown) {
        println!("  FAIL {f}");
    }
    assert!(t.pass >= PASS_FLOOR, "PASS {} fell below the floor {PASS_FLOOR}", t.pass);
    assert!(t.fail <= FAIL_CEILING, "FAIL {} rose above the ceiling {FAIL_CEILING}", t.fail);
    let unknown: Vec<&String> = t.failures.iter().filter(|f| !KNOWN_FAILING.iter().any(|k| f.starts_with(&format!("{k}: ")))).collect();
    assert!(unknown.is_empty(), "failing, not known: {unknown:?}");
}

fn pct(a: usize, b: usize) -> f64 {
    100.0 * a as f64 / b as f64
}

/// Falsification of the parity check: a case left uncounted is seen.
#[test]
fn parity_sees_a_case_left_uncounted() {
    let export = Export::parse(&text()).unwrap();
    let suite = suite_of(&export);
    let some = &export.cases[..200];
    let skipped = some[7].get("name").and_then(Json::as_str);
    let t = tally(&suite, some, skipped);
    assert_eq!(t.accounted() + 1, some.len(), "one case skipped, one fewer accounted for");
    assert_ne!(t.accounted(), some.len());
}

/// Falsification of the decoder: `every` read as `some` — a wrong decode,
/// still counted — loses passes the ratchet sees.
#[test]
fn a_wrong_decode_loses_passes() {
    std::panic::set_hook(Box::new(|_| {}));
    let export = Export::parse(&text()).unwrap();
    let suite = suite_of(&export);
    let every: Vec<Json> = export.cases.iter().filter(|j| j.get("ir").is_some_and(|i| i.to_text().contains("\"h\":\"every\""))).cloned().collect();
    assert!(every.len() > 500, "{} cases use every", every.len());
    let mangled: Vec<Json> = every.iter().map(|j| json::parse(&j.to_text().replace("\"h\":\"every\"", "\"h\":\"some\"")).unwrap()).collect();
    let (right, wrong) = (tally(&suite, &every, None), tally(&suite, &mangled, None));
    assert_eq!(right.accounted(), wrong.accounted(), "both counted in full");
    println!("every-cases: {} pass as decoded, {} with every read as some", right.pass, wrong.pass);
    assert!(wrong.pass + 100 < right.pass, "a wrong decode must cost passes: {} vs {}", wrong.pass, right.pass);
}

/// Falsification of the judge on version 2's assertion kinds: a passing
/// case given a wrong deep-equal, a wrong assert, a wrong assert-xml, a
/// wrong permutation reads FAIL.
#[test]
fn the_judge_sees_wrong_version_2_expectations() {
    let export = Export::parse(&text()).unwrap();
    let suite = suite_of(&export);
    let find = |pred: &dyn Fn(&Expect) -> bool| -> Case {
        export
            .cases
            .iter()
            .filter_map(|j| Case::decode(j).ok())
            .find(|c| c.expect.as_ref().is_some_and(pred) && run_case_in(&suite, c) == Verdict::Pass)
            .expect("a passing case of the kind")
    };
    let ir = |s: &str| Ir::decode(&json::parse(s).unwrap()).unwrap();
    let wrong_value = ir(r#"{"h":"integer","a":[424242]}"#);
    let false_ir = ir(r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"false","a":[]}"#);
    let mut c = find(&|e| matches!(e, Expect::DeepEqual(..)));
    c.expect = Some(Expect::DeepEqual("424242".into(), wrong_value.clone()));
    assert!(matches!(run_case_in(&suite, &c), Verdict::Fail(_)), "deep-equal: {}", c.name);
    let mut c = find(&|e| matches!(e, Expect::Assert(..)));
    c.expect = Some(Expect::Assert("false()".into(), false_ir));
    assert!(matches!(run_case_in(&suite, &c), Verdict::Fail(_)), "assert: {}", c.name);
    let mut c = find(&|e| matches!(e, Expect::Xml { .. }));
    c.expect = Some(Expect::Xml { value: "<not-this/>".into(), ignore_prefixes: false });
    assert!(matches!(run_case_in(&suite, &c), Verdict::Fail(_)), "xml: {}", c.name);
    let mut c = find(&|e| matches!(e, Expect::Permutation(..)));
    c.expect = Some(Expect::Permutation("424242".into(), wrong_value));
    assert!(matches!(run_case_in(&suite, &c), Verdict::Fail(_)), "permutation: {}", c.name);
    // a not-yet never passes: a form the plan does not model (an `if` of no operands) stays not-yet
    // whatever its expectation, an error-accepting one included (since
    // plan-0039 S4 no universe case is not yet, so the form is made here)
    let mut c = export.cases.iter().filter_map(|j| Case::decode(j).ok()).find(|c| run_case_in(&suite, c) == Verdict::Pass).unwrap();
    c.ir = Some(ir(r#"{"h":"if","a":[]}"#));
    c.expect = Some(Expect::Error(String::new()));
    assert!(matches!(run_case_in(&suite, &c), Verdict::NotYet { .. }), "{}", c.name);
}
