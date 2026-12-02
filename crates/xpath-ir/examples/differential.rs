//! The differential over ANY export file, version 1 or 2 (tests/differential.rs
//! runs the committed version-1 file, tests/universe.rs the version-2 universe):
//!
//!   cargo run --release -p weft-xpath-ir --example differential -- EXPORT.json [--failures] [--sets] [--verdicts FILE] [--only REGEX-FREE-SUBSTRING] [--quota steps=N,deadline=MS,memory=BYTES]
//!
//! Prints the totals, the not-yet buckets by key, the failure causes, and
//! with --sets the table by set (universe / decoded / pass / fail /
//! not-yet); every case in exactly one of pass, fail, not yet — a case that
//! does not decode is a not-yet under "decode", never dropped.

use std::collections::BTreeMap;
use weft_xpath_ir::export::Export;
use weft_xpath_ir::ir::Case;
use weft_xpath_ir::judge::{run_case_in, Suite, Verdict};

// a memory ceiling reads the counting allocator's count (--quota memory=)
#[global_allocator]
static METER: xdm::metered::Counting = xdm::metered::Counting;

/// `--quota steps=N,deadline=MS,memory=BYTES' (any of them): every case
/// armed with it, as a host would arm its evaluations (cl plan-0458,
/// decision 734: the bands under plan-0445's figures); none by default.
fn quota_arg(args: &[String]) -> Option<weft_xpath_ir::ctx::Quota> {
    let i = args.iter().position(|a| a == "--quota")?;
    let mut q = weft_xpath_ir::ctx::Quota::default();
    for kv in args[i + 1].split(',') {
        let (k, v) = kv.split_once('=').expect("--quota key=value,...");
        let n: u64 = v.parse().expect("--quota: a number");
        match k {
            "steps" => q.steps = Some(n),
            "deadline" => q.deadline = Some(std::time::Duration::from_millis(n)),
            "memory" => q.memory = Some(n),
            other => panic!("--quota: no limit {other}"),
        }
    }
    Some(q)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("usage: differential EXPORT.json [--failures] [--sets] [--verdicts FILE]");
    let only = args.iter().position(|a| a == "--only").map(|i| args[i + 1].clone());
    let quota = quota_arg(&args);
    weft_xpath_ir::ctx::set_case_quota(quota);
    let mut refused: BTreeMap<&'static str, usize> = BTreeMap::new();
    let text = std::fs::read_to_string(path).expect("readable export");
    let t = std::time::Instant::now();
    let export = Export::parse(&text).expect("an export");
    eprintln!("parsed in {:.1}s", t.elapsed().as_secs_f64());
    let mut suite = Suite::of(&export).expect("its environments and documents decode");
    // the universe's supplement beside it (plan-0034 S1), when there is one
    let supplement = std::path::Path::new(path).with_file_name("qt3-universe-modules.json");
    if let Ok(t) = std::fs::read_to_string(&supplement) {
        suite.add_modules(&weft_xpath_ir::json::parse(&t).expect("the supplement is JSON"));
    }
    eprintln!("suite in {:.1}s", t.elapsed().as_secs_f64());
    std::panic::set_hook(Box::new(|_| {}));
    // set -> [universe, decoded, pass, fail, not-yet]
    let mut by_set: BTreeMap<String, [usize; 5]> = BTreeMap::new();
    let mut buckets: BTreeMap<String, usize> = BTreeMap::new();
    let mut causes: BTreeMap<String, usize> = BTreeMap::new();
    let mut fails: BTreeMap<String, usize> = BTreeMap::new();
    let mut failures = Vec::new();
    let mut verdicts = String::new();
    let (mut pass, mut fail, mut not_yet, mut undecodable) = (0, 0, 0, 0);
    let started = std::time::Instant::now();
    let mut slow = Vec::new();
    for j in &export.cases {
        let name = j.get("name").and_then(|n| n.as_str()).unwrap_or("?").to_string();
        let set = j.get("set").and_then(|n| n.as_str()).unwrap_or("?").to_string();
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        if std::env::var("RIR_TRACE").is_ok() {
            eprintln!("CASE {name}");
        }
        let row = by_set.entry(set.clone()).or_default();
        row[0] += 1;
        let t0 = std::time::Instant::now();
        weft_xpath_ir::ctx::take_case_trip();
        let v = match Case::decode(j) {
            Ok(c) => {
                row[1] += 1;
                std::panic::catch_unwind(|| run_case_in(&suite, &c)).unwrap_or_else(|p| {
                    let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    Verdict::Fail(format!("panic: {msg}"))
                })
            }
            Err(e) => {
                undecodable += 1;
                weft_xpath_ir::judge::decode_not_yet(&e)
            }
        };
        let dt = t0.elapsed().as_secs_f64();
        if dt > 1.0 {
            slow.push((name.clone(), dt));
        }
        let (tag, detail) = match &v {
            Verdict::Pass => ("pass".to_string(), String::new()),
            Verdict::Fail(why) => ("fail".to_string(), why.clone()),
            Verdict::NotYet { bucket, key } => (format!("not-yet:{bucket}"), key.clone()),
        };
        let clean = |s: &str| s.replace(['\t', '\n'], " ").chars().take(200).collect::<String>();
        match quota {
            None => verdicts.push_str(&format!("{set}\t{name}\t{tag}\t{}\n", clean(&detail))),
            Some(_) => {
                let trip = weft_xpath_ir::ctx::take_case_trip();
                if let Some(q) = trip {
                    *refused.entry(q).or_default() += 1;
                }
                verdicts.push_str(&format!("{set}\t{name}\t{tag}\t{}\t{}\n", clean(&detail), trip.unwrap_or("")));
            }
        }
        match v {
            Verdict::Pass => {
                pass += 1;
                row[2] += 1
            }
            Verdict::Fail(why) => {
                fail += 1;
                row[3] += 1;
                let cause = if why.starts_with("wanted ") {
                    "raised the wrong code".to_string()
                } else if let Some(rest) = why.strip_prefix("unexpected [") {
                    format!("raised {} where a value was expected", &rest[..rest.find(']').unwrap_or(8).min(8)])
                } else if why.starts_with("expected error") {
                    "returned a value where an error was expected".to_string()
                } else if why.starts_with("panic") {
                    "panic".to_string()
                } else {
                    "wrong value".to_string()
                };
                *fails.entry(cause).or_default() += 1;
                failures.push(format!("{name}: {why}"));
            }
            Verdict::NotYet { bucket, key } => {
                not_yet += 1;
                row[4] += 1;
                *causes.entry(bucket.clone()).or_default() += 1;
                *buckets.entry(format!("{bucket}: {key}")).or_default() += 1;
            }
        }
    }
    let total = pass + fail + not_yet;
    let counted: usize = by_set.values().map(|r| r[0]).sum();
    assert_eq!(total, counted, "parity");
    if only.is_none() {
        assert_eq!(total, export.cases.len(), "parity against the file");
    }
    let pct = |n: usize| 100.0 * n as f64 / total.max(1) as f64;
    println!(
        "{path} (version {}): {total} cases; pass {pass} ({:.1}%), fail {fail} ({:.1}%), not yet {not_yet} ({:.1}%; {undecodable} undecodable) in {:.1}s",
        export.version,
        pct(pass),
        pct(fail),
        pct(not_yet),
        started.elapsed().as_secs_f64()
    );
    if quota.is_some() {
        println!("refused by a quota: {refused:?}");
    }
    if args.iter().any(|a| a == "--sets") {
        println!("{:<44} {:>8} {:>8} {:>6} {:>5} {:>8}", "set", "universe", "decoded", "pass", "fail", "not-yet");
        for (s, r) in &by_set {
            println!("{s:<44} {:>8} {:>8} {:>6} {:>5} {:>8}", r[0], r[1], r[2], r[3], r[4]);
        }
        let mut fam: BTreeMap<String, [usize; 5]> = BTreeMap::new();
        for (s, r) in &by_set {
            let f = fam.entry(s.split('/').next().unwrap_or(s).to_string()).or_default();
            for i in 0..5 {
                f[i] += r[i];
            }
        }
        println!("by family:");
        for (s, r) in &fam {
            println!("  {s:<42} {:>8} {:>8} {:>6} {:>5} {:>8}", r[0], r[1], r[2], r[3], r[4]);
        }
    }
    println!("not yet by cause: {causes:?}");
    let mut ranked: Vec<_> = buckets.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let show = if args.iter().any(|a| a == "--all-buckets") { ranked.len() } else { 60 };
    println!("not yet, largest buckets ({} keys):", ranked.len());
    for (k, n) in ranked.iter().take(show) {
        println!("  {n:>5}  {k}");
    }
    println!("failures by cause: {fails:?}");
    if !slow.is_empty() {
        slow.sort_by(|a, b| b.1.total_cmp(&a.1));
        println!("slow cases (over 1 s): {:?}", &slow[..slow.len().min(10)]);
    }
    if let Some(i) = args.iter().position(|a| a == "--verdicts") {
        std::fs::write(&args[i + 1], verdicts).expect("writable verdicts file");
    }
    if args.iter().any(|a| a == "--failures") {
        for f in &failures {
            println!("  FAIL {f}");
        }
    }
}
