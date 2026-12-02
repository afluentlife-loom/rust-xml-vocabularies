//! cl plan-0474 (decisions 761-763): fn:distinct-values' answers and its
//! time (the V and T cells), the axis step's document order with and
//! without a deadline held (the X cells), and the reads and asks plan-0469
//! left out (the E cells: one node pair's deep-equal, the DTD expansion's
//! body, the judge's parse, an argument's copy). This program's allocator
//! is xdm's counting one and, when QUOTA_0474_HOST names a byte count, a
//! HOST of that size, as plan-0469's cells have it. Each cell runs alone,
//! in a process of its own (QUOTA_0474_CELL names it, a release build);
//! unset, they skip. The PINS below run in every tier.

use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use xdm::metered::Counting;
use weft_xpath_ir::ctx::Quota;
use weft_xpath_ir::xquery::evaluate_text_message_limited_with_binary as evaluate;

/// The host's size in bytes (usize::MAX: none).
static HOST: AtomicUsize = AtomicUsize::new(usize::MAX);

struct Host;

fn past_the_host(more: usize) -> bool {
    let host = HOST.load(Ordering::Relaxed);
    host != usize::MAX && xdm::metered::live().saturating_add(more as isize) > host as isize
}

unsafe impl GlobalAlloc for Host {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if past_the_host(layout.size()) {
            return std::ptr::null_mut();
        }
        Counting.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if past_the_host(layout.size()) {
            return std::ptr::null_mut();
        }
        Counting.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        Counting.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if new_size > layout.size() && past_the_host(new_size - layout.size()) {
            return std::ptr::null_mut();
        }
        Counting.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static METER: Host = Host;

fn timed(text: &str, xp40: bool, quota: Quota) -> (Result<String, String>, Duration) {
    let t = xdm::host::elapsed();
    let r = evaluate(text, xp40, quota);
    (r, xdm::host::elapsed().since(t))
}

fn best(text: &str) -> (Result<String, String>, Duration) {
    let mut out = timed(text, true, Quota::default());
    // a call past two seconds is timed once (the base's quadratic calls)
    for _ in 0..if out.1 > Duration::from_secs(2) { 0 } else { 2 } {
        let next = timed(text, true, Quota::default());
        if next.1 < out.1 {
            out = next;
        }
    }
    out
}

fn shown(r: &Result<String, String>) -> String {
    match r {
        Ok(v) => format!("value {v:.120}"),
        Err(e) => format!("error {e:.240}"),
    }
}

/// The V cells (decision 761): fn:distinct-values' answers over values
/// its equality treats specially — each answer serialized with its type.
/// A cell's answer is the record's; the repair must leave each as it was
/// (V8's fn:duplicate-values excepted, the finer key the record names).
const V_CELLS: &[(&str, &str)] = &[
    ("V1 mixed numeric types", "(1, 1.0, 1e0, xs:float('1'))"),
    ("V2 NaN twice", "(xs:double('NaN'), xs:float('NaN'), xs:double('NaN'))"),
    ("V3 -0 and 0", "(-0e0, 0, 0e0)"),
    ("V4a the decimal/double trio", "(9007199254740993, 9007199254740992e0, 9007199254740992)"),
    ("V4b the trio, the double first", "(9007199254740992e0, 9007199254740993, 9007199254740992)"),
    ("V5 the float/decimal/double trio", "(xs:float('0.1'), 0.1, 0.1e0)"),
    ("V6 a collation", "('a', 'A', 'b'), 'http://www.w3.org/2013/collation/UCA?strength=primary'"),
    ("V7 timezones", "(xs:dateTime('2024-01-01T12:00:00Z'), xs:dateTime('2024-01-01T13:00:00+01:00'), xs:dateTime('2024-01-01T12:00:00'))"),
    ("V8 durations", "(xs:duration('PT1S'), xs:dayTimeDuration('PT1S'), xs:yearMonthDuration('P0M'), xs:dayTimeDuration('PT0S'))"),
    ("V9 strings and untyped", "('a', xs:untypedAtomic('a'), xs:anyURI('a'), 'b')"),
    ("V10 Gregorian", "(xs:gYear('2024Z'), xs:gYear('2024'), xs:gYear('2024+01:00'))"),
    ("V11 QNames and binaries", "(QName('u', 'p:a'), QName('u', 'q:a'), xs:hexBinary('0A'), xs:hexBinary('0a'), xs:base64Binary('Cg=='))"),
];

/// Each V cell's answer under F (fn:distinct-values, fn:duplicate-values),
/// every item with its type.
fn v_answer(f: &str, args: &str, xp40: bool) -> String {
    let text = format!("string-join({f}({args}) ! (string(.) || ' as ' || (if (. instance of xs:double) then 'xs:double' else if (. instance of xs:float) then 'xs:float' else if (. instance of xs:integer) then 'xs:integer' else if (. instance of xs:decimal) then 'xs:decimal' else if (. instance of xs:dayTimeDuration) then 'xs:dayTimeDuration' else if (. instance of xs:yearMonthDuration) then 'xs:yearMonthDuration' else if (. instance of xs:untypedAtomic) then 'xs:untypedAtomic' else if (. instance of xs:anyURI) then 'xs:anyURI' else 'other')), '; ')");
    shown(&evaluate(&text, xp40, Quota::default()))
}

/// The T cells: one call over 20,000 distinct values of a kind, the
/// call's time apart from its input's (as plan-0469's census timed).
const T_CELLS: &[(&str, &str, &str)] = &[
    ("T1 fn:distinct-values, 20,000 integers", "declare variable $n external := 20000; declare variable $in := 1 to $n;", "count(distinct-values($in))"),
    ("T2 fn:distinct-values, 20,000 dateTimes", "declare variable $n external := 20000; declare variable $in := (1 to $n) ! (xs:dateTime('2024-01-01T00:00:00Z') + xs:dayTimeDuration('PT1S') * .);", "count(distinct-values($in))"),
    ("T3 fn:distinct-values, 20,000 strings", "declare variable $n external := 20000; declare variable $in := (1 to $n) ! string(.);", "count(distinct-values($in))"),
    ("T4 fn:distinct-values, 20,000 durations", "declare variable $n external := 20000; declare variable $in := (1 to $n) ! (xs:dayTimeDuration('PT1S') * .);", "count(distinct-values($in))"),
    ("T5 fn:distinct-values, 20,000 doubles", "declare variable $n external := 20000; declare variable $in := (1 to $n) ! (. div 7e0);", "count(distinct-values($in))"),
    ("T6 fn:duplicate-values, 20,000 dateTimes", "declare variable $n external := 20000; declare variable $in := (1 to $n) ! (xs:dateTime('2024-01-01T00:00:00Z') + xs:dayTimeDuration('PT1S') * .);", "count(duplicate-values($in))"),
    ("T7 fn:distinct-values, 250,000 integers", "declare variable $n external := 250000; declare variable $in := 1 to $n;", "count(distinct-values($in))"),
];

/// The X cells (decision 762): plan-0469's D17, `$in//a//a' over 2,500
/// nested elements, with no limit, with a deadline held far past the call
/// (the deadline-aware sort's cost), and under 10 ms.
const X_TEXT: &str = "declare variable $n external := 2500; declare variable $in := parse-xml(string-join((replicate('<a>', $n), replicate('</a>', $n))));";

/// The E cells (decision 763): each door's text, and the quota it runs
/// under (E3 is a row of an export, run by the XQuery runner).
fn e_cell(which: &str) -> Option<(&'static str, String, Quota)> {
    let ms = |m| Quota { deadline: Some(Duration::from_millis(m)), ..Quota::default() };
    let mib = |m: u64| Quota { memory: Some(m << 20), ..Quota::default() };
    Some(match which {
        "E1" => (
            "one node pair's deep-equal",
            "declare variable $n external := 1000; declare variable $s := string-join(replicate(string-join(replicate('abcdefgh', 125)), $n)); deep-equal(<a>{$s}</a>, <a>{$s}</a>, 'http://www.w3.org/2013/collation/UCA')".into(),
            ms(10),
        ),
        "E1n" => ("one node pair's deep-equal, input alone", "declare variable $n external := 1000; declare variable $s := string-join(replicate(string-join(replicate('abcdefgh', 125)), $n)); string-length(string(<a>{$s}</a>)) * 2".into(), ms(10)),
        "E2" => (
            "the DTD expansion's body",
            "declare variable $n external := 2500; declare variable $in := string-join(('<!DOCTYPE r [<!ENTITY e \"', string-join(replicate('x', 40)), '\">]><r>', string-join(replicate(string-join(replicate('&amp;e;', 1000)), $n)), '</r>')); string-length(string(parse-xml($in)))".into(),
            mib(64),
        ),
        "E4" => ("an argument's copy (fn:translate)", "declare variable $n external := 64000; declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), $n)); string-length(translate($in, 'y', 'z'))".into(), ms(10)),
        "E4n" => ("an argument's copy (fn:translate), input alone", "declare variable $n external := 64000; declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), $n)); string-length($in)".into(), ms(10)),
        "E4u" => ("an argument's copy (fn:upper-case)", "declare variable $n external := 64000; declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), $n)); string-length(upper-case($in))".into(), ms(10)),
        _ => return None,
    })
}

/// An XQuery export of one row, its query QUERY and its expectation
/// EXPECT (a JSON object), as EXPORT-XQUERY-CASES writes one.
fn export_of(query: &str, expect: weft_xpath_ir::json::Json) -> String {
    use weft_xpath_ir::json::Json;
    let row = Json::Obj(vec![
        ("name".into(), Json::Str("plan-0474-judge".into())),
        ("set".into(), Json::Str("plan-0474".into())),
        ("expr".into(), Json::Str(query.into())),
        ("env".into(), Json::Null),
        ("base".into(), Json::Str("file:///qt3tests/plan-0474.xml".into())),
        ("xpath10".into(), Json::Bool(false)),
        ("default-collation".into(), Json::Null),
        ("ir".into(), Json::Null),
        ("expect".into(), expect),
    ]);
    let mut text = String::new();
    row.write(&mut text);
    format!("{{\"format\":\"qt3-xquery-cases\",\n\"version\":4,\n\"subset\":\"xquery\",\n\"corpus\":\"qt3tests-pin\",\n\"virtual-root\":\"file:///qt3tests/\",\n\"grammars\":[\"xquery-grammar-31.json\",\"xquery-grammar-40.json\"],\n\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n{text}\n]}}\n")
}

/// E3: a row whose evaluation is one small element and whose
/// expectation is that element serialized around N blank characters
/// (insignificant to the judge, but parsed by it), run under QUOTA.
fn e3_verdict(blank: usize, quota: Option<Quota>) -> (weft_xpath_ir::judge::Verdict, Option<&'static str>) {
    use weft_xpath_ir::json::Json;
    let expected = format!("<r>{}</r>", " ".repeat(blank));
    let text = export_of("<r/>", Json::Obj(vec![("kind".into(), Json::Str("xml".into())), ("value".into(), Json::Str(expected))]));
    weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, || {
        let export = weft_xpath_ir::export::Export::parse(&text).expect("the export decodes");
        let xs = weft_xpath_ir::xquery::XqSuite::of(&export).expect("its suite decodes");
        weft_xpath_ir::ctx::set_case_quota(quota);
        weft_xpath_ir::ctx::take_case_trip();
        let v = weft_xpath_ir::xquery::run_row(&xs, &export.cases[0]).0;
        weft_xpath_ir::ctx::set_case_quota(None);
        (v, weft_xpath_ir::ctx::take_case_trip())
    })
    .unwrap()
}

#[test]
fn cells() {
    let Ok(which) = std::env::var("QUOTA_0474_CELL") else {
        eprintln!("skipped: QUOTA_0474_CELL names the cell (cl plan-0474's measurements)");
        return;
    };
    if let Ok(h) = std::env::var("QUOTA_0474_HOST") {
        HOST.store(h.parse().expect("QUOTA_0474_HOST: bytes"), Ordering::Relaxed);
    }
    println!();
    match which.as_str() {
        "V" => {
            for (name, args) in V_CELLS {
                for (f, xp40) in [("distinct-values", false), ("distinct-values", true), ("duplicate-values", true)] {
                    println!("{name}\t{f} {}\t{}", if xp40 { "4.0" } else { "3.1" }, v_answer(f, args, xp40));
                }
            }
        }
        "T" => {
            for (name, prolog, call) in T_CELLS {
                let (r0, t0) = best(&format!("{prolog} count($in)"));
                let (r1, t1) = best(&format!("{prolog} {call}"));
                println!("{name}\tinput {:.3} ms ({})\twith the call {:.3} ms\tthe call {:.3} ms\t{}", t0.as_secs_f64() * 1e3, shown(&r0), t1.as_secs_f64() * 1e3, (t1.saturating_sub(t0)).as_secs_f64() * 1e3, shown(&r1));
            }
        }
        "X" => {
            let text = format!("{X_TEXT} count($in//a//a)");
            let (r0, t0) = best(&format!("{X_TEXT} count($in)"));
            println!("X0 input alone\t{}\t{:.3} ms", shown(&r0), t0.as_secs_f64() * 1e3);
            for (label, quota) in [("X1 no limit", Quota::default()), ("X2 a deadline of 60 s held", Quota { deadline: Some(Duration::from_secs(60)), ..Quota::default() })] {
                let mut times = Vec::new();
                let mut last = None;
                for _ in 0..5 {
                    let (r, t) = timed(&text, true, quota);
                    times.push(t.as_secs_f64() * 1e3);
                    last = Some(r);
                }
                times.sort_by(|a, b| a.partial_cmp(b).unwrap());
                println!("{label}\t{}\tbest {:.3} ms\tmedian {:.3} ms\tof five {:?}", shown(last.as_ref().unwrap()), times[0], times[2], times.iter().map(|t| (t * 10.0).round() / 10.0).collect::<Vec<_>>());
            }
            let (r, t) = timed(&text, true, Quota { deadline: Some(Duration::from_millis(10)), ..Quota::default() });
            println!("X3 a deadline of 10 ms\t{}\t{:.3} ms", shown(&r), t.as_secs_f64() * 1e3);
        }
        "E3" => {
            for (label, blank, quota) in [("none", 4 << 20, None), ("memory 1 MiB", 4 << 20, Some(Quota { memory: Some(1 << 20), ..Quota::default() })), ("deadline 20 ms", 64 << 20, Some(Quota { deadline: Some(Duration::from_millis(20)), ..Quota::default() }))] {
                let t = xdm::host::elapsed();
                let (v, trip) = e3_verdict(blank, quota);
                println!("E3 the judge's parse ({} MiB of blanks)\t{label}\t{:.160}\ttrip {trip:?}\t{:.3} ms", blank >> 20, format!("{v:?}"), xdm::host::elapsed().since(t).as_secs_f64() * 1e3);
            }
        }
        "E4c" => {
            // the copy string_arg makes, alone: a 64 MB string's to_string
            let held: std::rc::Rc<str> = std::rc::Rc::from("x".repeat(64_000_000));
            let mut times = Vec::new();
            for _ in 0..5 {
                let t = xdm::host::elapsed();
                let copy = held.to_string();
                times.push(xdm::host::elapsed().since(t).as_secs_f64() * 1e3);
                std::hint::black_box(copy);
            }
            println!("E4c a 64 MB string's copy (string_arg's to_string)	{:?} ms", times.iter().map(|t| (t * 1000.0).round() / 1000.0).collect::<Vec<_>>());
        }
        e => {
            let (name, text, quota) = e_cell(e).unwrap_or_else(|| panic!("no cell {e}"));
            let mut quota = if std::env::var("QUOTA_0474_NONE").is_ok() { Quota::default() } else { quota };
            // an argument's copy: the deadline QUOTA_0474_MARGIN_US (5 ms
            // unset) past the time the input alone takes, so what passes it
            // is the call's own
            if e.starts_with("E4") && e != "E4n" && quota.deadline.is_some() {
                let (_, t0) = best(&e_cell("E4n").expect("E4n").1);
                let margin = std::env::var("QUOTA_0474_MARGIN_US").ok().map_or(5000, |m| m.parse().expect("QUOTA_0474_MARGIN_US: us"));
                quota.deadline = Some(t0 + Duration::from_micros(margin));
            }
            let (r, t) = timed(&text, true, quota);
            println!("{e} {name}\tquota {quota:?}\t{}\t{:.3} ms", shown(&r), t.as_secs_f64() * 1e3);
        }
    }
}

/// THE V PINS (decision 761): each V cell's answer, as the record's S1
/// measured it at the base, under the bucketed walk — fn:duplicate-values'
/// V8 the one answer the repair moved (its key had been the type name,
/// finer than the equality). V5's and V11's fn:distinct-values under 4.0
/// are the CL engine's since cl plan-0505 (decision 823: F&O 4.0's
/// equality, a decimal against a double exactly, the two binary types one).
const V_PINS: &[(&str, &str, bool, &str)] = &[
    ("V1", "distinct-values", true, "1 as xs:integer"),
    ("V2", "distinct-values", true, "NaN as xs:double"),
    ("V3", "distinct-values", true, "-0 as xs:double"),
    ("V4a", "distinct-values", false, "9007199254740993 as xs:integer; 9007199254740992 as xs:integer"),
    ("V4b", "distinct-values", false, "9.007199254740992E15 as xs:double"),
    ("V5", "distinct-values", true, "0.1 as xs:float; 0.1 as xs:decimal; 0.1 as xs:double"),
    ("V5", "duplicate-values", true, ""),
    ("V7", "distinct-values", true, "2024-01-01T12:00:00Z as other"),
    ("V8", "distinct-values", true, "PT1S as other; P0M as xs:yearMonthDuration"),
    ("V8", "duplicate-values", true, "PT1S as xs:dayTimeDuration; PT0S as xs:dayTimeDuration"),
    ("V9", "distinct-values", true, "a as other; b as other"),
    ("V10", "distinct-values", true, "2024Z as other; 2024+01:00 as other"),
    ("V11", "distinct-values", true, "p:a as other; 0A as other"),
    ("V11", "duplicate-values", true, "q:a as other; 0A as other"),
];

#[test]
fn distinct_values_answers_as_the_base() {
    let mut wrong = Vec::new();
    for (cell, f, xp40, want) in V_PINS {
        let (_, args) = V_CELLS.iter().find(|(n, _)| n.split(' ').next() == Some(*cell)).expect("a V cell");
        let got = v_answer(f, args, *xp40);
        if got != format!("value {want}") {
            wrong.push(format!("{cell} {f}: {got}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// THE ORDER PIN (decision 762): a descendant step over nested elements,
/// each node's depth in the order the step returns them, the same with a
/// deadline held far away (the keyed merge) as with none (the base's sort).
#[test]
fn document_order_with_a_deadline_held_is_the_base_order() {
    let text = "declare variable $n external := 600; declare variable $in := parse-xml(string-join((replicate('<a><b/>', $n), replicate('</a>', $n)))); string-join(($in//a//* , $in//b/..//b) ! (name() || count(ancestor::*)), ' ')";
    let none = evaluate(text, true, Quota::default());
    let held = evaluate(text, true, Quota { deadline: Some(Duration::from_secs(3600)), ..Quota::default() });
    assert!(none.is_ok(), "{none:?}");
    assert_eq!(none, held);
}

/// PROLOG with its `$n external := N' made N times K: a row's work grown
/// for a build that finishes it before its deadline (an optimised one —
/// the js tier's, cl plan-0559; the rows are sized for a debug build,
/// which refuses each at K 1).
fn scaled(prolog: &str, k: usize) -> String {
    const AT: &str = "$n external := ";
    let Some(i) = prolog.find(AT) else { return prolog.to_string() };
    let from = i + AT.len();
    let end = from + prolog[from..].find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
    let n: usize = prolog[from..end].parse().expect("$n's value");
    format!("{}{}{}", &prolog[..from], n * k, &prolog[end..])
}

/// THE E PINS (decision 763). E1: one node pair's deep-equal under a
/// collation refused inside the pair, naming fn:deep-equal.
#[test]
fn one_node_pairs_deep_equal_reads_the_deadline() {
    let base = "declare variable $n external := 200; declare variable $s := string-join(replicate(string-join(replicate('abcdefgh', 125)), $n));";
    // finished before its deadline, tried again with four times the work,
    // to 64 (scaled)
    let mut k = 1;
    let r = loop {
        let prolog = scaled(base, k);
        let (_, setup) = timed(&format!("{prolog} string-length(string(<a>{{$s}}</a>)) * 2"), true, Quota::default());
        let deadline = (2 * setup + Duration::from_millis(10)).max(Duration::from_millis(20));
        let call = format!("{prolog} deep-equal(<a>{{$s}}</a>, <a>{{$s}}</a>, 'http://www.w3.org/2013/collation/UCA')");
        assert_eq!(evaluate(&call, true, Quota::default()).as_deref(), Ok("true"));
        let r = evaluate(&call, true, Quota { deadline: Some(deadline), ..Quota::default() });
        if r.is_err() || k == 64 {
            break r;
        }
        k *= 4;
    };
    assert!(matches!(&r, Err(m) if m.starts_with("XPDY0130 quota-deadline: fn:deep-equal ")), "{r:?}");
}

/// E2: the DTD expansion's body asked for as it grows, refused naming the
/// parse with what it holds under the ceiling (the base held the whole
/// expansion first).
#[test]
fn the_dtd_expansion_asks_before_it_grows() {
    let text = "declare variable $n external := 100; declare variable $in := string-join(('<!DOCTYPE r [<!ENTITY e \"', string-join(replicate('x', 40)), '\">]><r>', string-join(replicate(string-join(replicate('&amp;e;', 1000)), $n)), '</r>')); string-length(string(parse-xml($in)))";
    assert_eq!(evaluate(text, true, Quota::default()).as_deref(), Ok("4000000"));
    let ceiling = 2u64 << 20;
    let r = evaluate(text, true, Quota { memory: Some(ceiling), ..Quota::default() });
    let held = r.as_ref().err().and_then(|m| m.strip_prefix("XPDY0130 quota-memory: fn:parse-xml asks for ")).and_then(|m| m.split(", ").nth(1)).and_then(|h| h.strip_suffix(" held")).and_then(|h| h.parse::<u64>().ok());
    assert!(held.is_some_and(|h| h <= ceiling), "{r:?}");
}

/// E3: the judge outside the case's quota — a row whose result passes, its
/// expected text 4 MiB the judge parses, under a ceiling of 1 MiB.
#[test]
fn the_judge_is_not_the_case() {
    assert_eq!(e3_verdict(4 << 20, None).0, weft_xpath_ir::judge::Verdict::Pass);
    assert_eq!(e3_verdict(4 << 20, Some(Quota { memory: Some(1 << 20), ..Quota::default() })).0, weft_xpath_ir::judge::Verdict::Pass);
}
