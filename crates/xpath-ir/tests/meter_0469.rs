//! cl plan-0469 (decisions 751 and 752): the C class's H CELLS — one call
//! of a builtin plan-0458's census left unasked that would take more
//! memory than its host has, from an input under the evaluation's
//! ceiling — and the long builtins' D CELLS — one call that runs far past
//! a deadline of 10 ms. This program's allocator is xdm's counting one
//! and, when QUOTA_0469_HOST names a byte count, a HOST of that size, as
//! plan-0458's cells have it (an allocation past it fails, and the process
//! aborts as a device that runs out does). Each cell runs alone, in a
//! process of its own (QUOTA_0469_CELL=H… or D… under /usr/bin/time -l, a
//! release build); QUOTA_0469_CELL=L measures the census of the long
//! builtins. Unset, they skip. The PINS below run in every tier.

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

/// The H cells: the C list by name (the record's s1-census.txt), each
/// cell's input built under the ceiling, as $in, by calls the census
/// already asks for (plan-0458) — an XML text of five million empty
/// elements, a JSON text of ten million numbers, eight million quotation
/// marks, seven million U+FDFA, twenty million characters, two thousand
/// nested elements around a million characters, five thousand nested
/// empty elements, ten million octets — and its one call.
fn h_cell(which: &str) -> Option<(&'static str, &'static str, &'static str)> {
    const XML: &str = "declare variable $in := string-join(('<r>', replicate(string-join(replicate('<a/>', 1000)), 5000), '</r>'));";
    const JSON: &str = "declare variable $in := string-join(('[', replicate(string-join(replicate('0,', 1000)), 10000), '0]'));";
    const N: &str = "declare variable $n external := 1000000000;";
    Some(match which {
        "H1" => ("fn:parse-xml", XML, "count(parse-xml($in)/r/a)"),
        "H2" => ("fn:parse-xml-fragment", "declare variable $in := string-join(replicate(string-join(replicate('<a/>', 1000)), 5000));", "count(parse-xml-fragment($in)/a)"),
        "H3" => ("fn:parse-json", JSON, "array:size(parse-json($in))"),
        "H4" => ("fn:json-to-xml", JSON, "count(json-to-xml($in)/*/*)"),
        "H5" => ("fn:xml-to-json", "declare variable $in := string-join(replicate(string-join(replicate('\"', 1000)), 8000));", "string-length(xml-to-json(<string xmlns='http://www.w3.org/2005/xpath-functions'>{$in}</string>))"),
        "H6" => ("fn:normalize-unicode", "declare variable $in := string-join(replicate(string-join(replicate('&#xFDFA;', 1000)), 7000));", "string-length(normalize-unicode($in, 'NFKD'))"),
        "H7" => ("fn:collation-key", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 20000));", "exists(collation-key($in, 'http://www.w3.org/2013/collation/UCA'))"),
        "H8" => ("a node's string value", "declare variable $in := string-join((replicate('<a>', 2000), string-join(replicate(string-join(replicate('x', 1000)), 1000)), replicate('</a>', 2000)));", "count(data(parse-xml($in)//a))"),
        "H9" => ("an axis step", "declare variable $in := string-join((replicate('<a>', 5000), replicate('</a>', 5000)));", "count(parse-xml($in)//a//a)"),
        "H10" => ("bin:pad-left", N, "exists(bin:pad-left(xs:hexBinary('00'), $n))"),
        "H11" => ("bin:pad-right", N, "exists(bin:pad-right(xs:hexBinary('00'), $n))"),
        // found in S1, not registered: a node constructor copies its content
        "H13" => ("a node constructor", "declare variable $in := parse-xml(string-join(('<a>', string-join(replicate(string-join(replicate('x', 1000)), 1000)), '</a>')));", "count(<r>{replicate($in, 2000)}</r>/a)"),
        "H12" => ("bin:to-octets", "declare variable $n external := 10000000; declare variable $in := bin:pad-left(xs:hexBinary(''), $n);", "count(bin:to-octets($in))"),
        _ => return None,
    })
}

/// The census of the long builtins: each candidate's input (its own
/// prolog, read by `count($in)' alone) and its one call, at a size whose
/// input the evaluation holds in at most 16 MiB and whose result in at
/// most 64 MiB (plan-0445 F6's figure (b)). LONG: the call past 10 ms.
const CANDIDATES: &[(&str, &str, &str)] = &[
    ("fn:sort", "declare variable $in := reverse(1 to 250000);", "count(sort($in))"),
    ("array:sort", "declare variable $in := array{reverse(1 to 250000)};", "array:size(array:sort($in))"),
    ("fn:distinct-values", "declare variable $in := 1 to 20000;", "count(distinct-values($in))"),
    ("fn:duplicate-values", "declare variable $in := 1 to 250000;", "count(duplicate-values($in))"),
    ("fn:index-of", "declare variable $in := 1 to 250000;", "count(index-of($in, 0))"),
    ("fn:deep-equal", "declare variable $in := 1 to 250000;", "deep-equal($in, reverse(reverse($in)))"),
    ("fn:all-equal", "declare variable $in := replicate(1, 250000);", "all-equal($in)"),
    ("fn:all-different", "declare variable $in := 1 to 250000;", "all-different($in)"),
    ("fn:matches", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 16000));", "matches($in, 'y')"),
    ("fn:matches (backtracking)", "declare variable $in := string-join(replicate('a', 25));", "matches($in, '^(a|aa)*(\\1)c$')"),
    ("fn:replace", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 16000));", "string-length(replace($in, 'x', 'y'))"),
    ("fn:tokenize", "declare variable $in := string-join(replicate(string-join(replicate(',', 1000)), 500));", "count(tokenize($in, ','))"),
    ("fn:analyze-string", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 100));", "count(analyze-string($in, 'x')/*)"),
    ("fn:string-join", "declare variable $in := replicate(string-join(replicate('x', 1000)), 16000);", "string-length(string-join($in, ','))"),
    ("fn:serialize", "declare variable $in := parse-xml(string-join(('<r>', replicate(string-join(replicate('<a>x</a>', 1000)), 200), '</r>')));", "string-length(serialize($in))"),
    ("fn:parse-xml", "declare variable $in := string-join(('<r>', replicate(string-join(replicate('<a/>', 1000)), 1000), '</r>'));", "count(parse-xml($in)/r/a)"),
    ("fn:parse-xml-fragment", "declare variable $in := string-join(replicate(string-join(replicate('<a/>', 1000)), 1000));", "count(parse-xml-fragment($in)/a)"),
    ("fn:parse-json", "declare variable $in := string-join(('[', replicate(string-join(replicate('0,', 1000)), 500), '0]'));", "array:size(parse-json($in))"),
    ("fn:json-to-xml", "declare variable $in := string-join(('[', replicate(string-join(replicate('0,', 1000)), 500), '0]'));", "count(json-to-xml($in)/*/*)"),
    ("fn:xml-to-json", "declare variable $in := json-to-xml(string-join(('[', replicate(string-join(replicate('0,', 1000)), 100), '0]')));", "string-length(xml-to-json($in))"),
    ("fn:normalize-unicode", "declare variable $in := string-join(replicate(string-join(replicate('&#xFDFA;', 1000)), 700));", "string-length(normalize-unicode($in, 'NFKD'))"),
    ("fn:collation-key", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 2000));", "exists(collation-key($in, 'http://www.w3.org/2013/collation/UCA'))"),
    ("fn:replicate", "declare variable $in := 1000000;", "count(replicate('x', $in))"),
    ("to", "declare variable $in := 1000000;", "count(1 to $in)"),
    ("fn:string (a node's string value)", "declare variable $in := parse-xml(string-join(('<r>', replicate(string-join(replicate('<a>x</a>', 1000)), 200), '</r>')));", "string-length(string($in))"),
    ("an axis step (document order)", "declare variable $in := parse-xml(string-join((replicate('<a>', 1500), replicate('</a>', 1500))));", "count($in//a//a)"),
    ("fn:contains (a collation)", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 2000));", "contains($in, 'y', 'http://www.w3.org/2013/collation/UCA')"),
    ("fn:compare (a collation)", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 2000));", "compare($in, $in || 'y', 'http://www.w3.org/2013/collation/UCA')"),
    ("fn:graphemes", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 1000));", "count(graphemes($in))"),
    ("fn:characters", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 1000));", "count(characters($in))"),
    ("fn:string-to-codepoints", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 1000));", "count(string-to-codepoints($in))"),
    ("fn:upper-case", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 16000));", "string-length(upper-case($in))"),
    ("fn:translate", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 16000));", "string-length(translate($in, 'x', 'y'))"),
    ("fn:codepoints-to-string", "declare variable $in := replicate(120, 250000);", "string-length(codepoints-to-string($in))"),
    ("fn:matches (backtracking, 40)", "declare variable $in := string-join(replicate('a', 40));", "matches($in, '^(a|aa)*(\\1)c$')"),
    ("fn:innermost", "declare variable $in := parse-xml(string-join(('<r>', replicate('<a/>', 20000), '</r>')));", "count(innermost($in//node()))"),
    ("= (a general comparison)", "declare variable $in := 1 to 20000;", "$in = (for $i in $in return -$i)"),
    ("fn:lower-case", "declare variable $in := string-join(replicate(string-join(replicate('X', 1000)), 16000));", "string-length(lower-case($in))"),
    ("fn:outermost", "declare variable $in := parse-xml(string-join(('<r>', replicate('<a/>', 20000), '</r>')));", "count(outermost($in//node()))"),
    ("fn:substring-before (a collation)", "declare variable $in := string-join(replicate(string-join(replicate('x', 1000)), 2000));", "string-length(substring-before($in, 'y', 'http://www.w3.org/2013/collation/UCA'))"),
];

fn timed(text: &str, quota: Quota) -> (Result<String, String>, Duration) {
    let t = xdm::host::elapsed();
    let r = evaluate(text, true, quota);
    (r, xdm::host::elapsed().since(t))
}

fn best(text: &str) -> (Result<String, String>, Duration) {
    let mut out = timed(text, Quota::default());
    for _ in 0..2 {
        let next = timed(text, Quota::default());
        if next.1 < out.1 {
            out = next;
        }
    }
    out
}

/// A string of K thousand copies of C, built in two calls.
macro_rules! thousands {
    ($c:literal, $k:literal) => {
        concat!("string-join(replicate(string-join(replicate('", $c, "', 1000)), ", $k, "))")
    };
}

/// A string of $n thousand copies of C, $n declared external so the
/// planner cannot fold it before the evaluation's clock is running.
macro_rules! thousands_n {
    ($c:literal) => {
        concat!("string-join(replicate(string-join(replicate('", $c, "', 1000)), $n))")
    };
}

/// The D cells: each long builtin of the census (the record's
/// s1-long.txt), its input built by calls that are not long and held in at
/// most 16 MiB (the census's bound), its one call made long by its work
/// (a collation, a character that escapes, a map searched) where its
/// size alone would not.
const D_CELLS: &[(&str, &str, &str)] = &[
    ("fn:sort", "declare variable $n external := 250000; declare variable $in := reverse(1 to $n);", "count(sort($in))"),
    ("array:sort", "declare variable $n external := 250000; declare variable $in := array{reverse(1 to $n)};", "array:size(array:sort($in))"),
    // linear since cl plan-0474 (decision 761): long by its size, as
    // fn:duplicate-values is
    ("fn:distinct-values", "declare variable $n external := 250000; declare variable $in := 1 to $n;", "count(distinct-values($in))"),
    ("fn:deep-equal", "declare variable $n external := 250000; declare variable $in := replicate('abcdefgh', $n);", "deep-equal($in, $in, 'http://www.w3.org/2013/collation/UCA')"),
    ("fn:all-equal", "declare variable $n external := 250000; declare variable $in := replicate('abcdefgh', $n);", "all-equal($in, 'http://www.w3.org/2013/collation/UCA')"),
    ("fn:replace", concat!("declare variable $n external := 16000; declare variable $in := ", thousands_n!("x"), ";"), "string-length(replace($in, 'x', 'y'))"),
    ("fn:tokenize", concat!("declare variable $n external := 2000; declare variable $in := ", thousands_n!(","), ";"), "count(tokenize($in, ','))"),
    ("fn:analyze-string", concat!("declare variable $n external := 500; declare variable $in := ", thousands_n!("x"), ";"), "count(analyze-string($in, 'x')/*)"),
    ("fn:serialize", "declare variable $n external := 100000; declare variable $in := 1 to $n;", "string-length(serialize($in))"),
    ("fn:parse-xml", concat!("declare variable $n external := 2000; declare variable $in := string-join(('<r>', ", thousands_n!("<a/>"), ", '</r>'));"), "count(parse-xml($in)/r/a)"),
    ("fn:parse-xml-fragment", concat!("declare variable $n external := 2000; declare variable $in := ", thousands_n!("<a/>"), ";"), "count(parse-xml-fragment($in)/a)"),
    ("fn:parse-json", concat!("declare variable $n external := 3000; declare variable $in := string-join(('[', ", thousands_n!("0,"), ", '0]'));"), "array:size(parse-json($in))"),
    ("fn:json-to-xml", concat!("declare variable $n external := 1000; declare variable $in := string-join(('[', ", thousands_n!("0,"), ", '0]'));"), "count(json-to-xml($in)/*/*)"),
    ("fn:xml-to-json", concat!("declare variable $n external := 2000; declare variable $in := ", thousands_n!("&#x7F;"), ";"), "string-length(xml-to-json(<string xmlns='http://www.w3.org/2005/xpath-functions'>{$in}</string>))"),
    ("fn:normalize-unicode", concat!("declare variable $n external := 1400; declare variable $in := ", thousands_n!("&#xFDFA;"), ";"), "string-length(normalize-unicode($in, 'NFKD'))"),
    ("fn:collation-key", concat!("declare variable $n external := 6000; declare variable $in := ", thousands_n!("x"), ";"), "exists(collation-key($in, 'http://www.w3.org/2013/collation/UCA'))"),
    ("an axis step", "declare variable $n external := 2500; declare variable $in := parse-xml(string-join((replicate('<a>', $n), replicate('</a>', $n))));", "count($in//a//a)"),
    ("fn:contains", concat!("declare variable $n external := 4000; declare variable $in := ", thousands_n!("x"), ";"), "contains($in, 'y', 'http://www.w3.org/2013/collation/UCA')"),
    ("fn:compare", concat!("declare variable $n external := 4000; declare variable $in := ", thousands_n!("x"), ";"), "compare($in, $in || 'y', 'http://www.w3.org/2013/collation/UCA')"),
    ("fn:graphemes", concat!("declare variable $n external := 5000; declare variable $in := ", thousands_n!("x"), ";"), "count(graphemes($in))"),
    ("fn:characters", concat!("declare variable $n external := 4000; declare variable $in := ", thousands_n!("x"), ";"), "count(characters($in))"),
    ("fn:upper-case", concat!("declare variable $n external := 16000; declare variable $in := ", thousands_n!("x"), ";"), "string-length(upper-case($in))"),
    ("fn:translate", concat!("declare variable $n external := 1000; declare variable $in := ", thousands_n!("x"), "; declare variable $map := string-join(replicate('a', 100));"), "string-length(translate($in, $map, ''))"),
    ("fn:innermost", "declare variable $n external := 20000; declare variable $in := parse-xml(string-join(('<r>', replicate('<a/>', $n), '</r>')));", "count(innermost($in//node()))"),
    ("a general comparison", "declare variable $n external := 5000; declare variable $in := 1 to $n;", "$in = (for $i in $in return -$i)"),
    ("fn:lower-case", concat!("declare variable $n external := 16000; declare variable $in := ", thousands_n!("X"), ";"), "string-length(lower-case($in))"),
    ("fn:substring-before", concat!("declare variable $n external := 4000; declare variable $in := ", thousands_n!("x"), ";"), "string-length(substring-before($in, 'y', 'http://www.w3.org/2013/collation/UCA'))"),
    ("fn:duplicate-values", "declare variable $n external := 250000; declare variable $in := 1 to $n;", "count(duplicate-values($in))"),
    ("fn:all-different", "declare variable $n external := 250000; declare variable $in := 1 to $n;", "all-different($in)"),
];

/// The D cell of WHICH (D1 …): its name and text.
fn d_cell(which: &str) -> Option<(&'static str, String)> {
    let i: usize = which.strip_prefix('D')?.parse().ok()?;
    let (name, prolog, call) = D_CELLS.get(i.checked_sub(1)?)?;
    Some((name, format!("{prolog} {call}")))
}

fn shown(r: &Result<String, String>) -> String {
    match r {
        Ok(v) => format!("value {v:.80}"),
        Err(e) => format!("error {e:.240}"),
    }
}

#[test]
fn cells() {
    let Ok(which) = std::env::var("QUOTA_0469_CELL") else {
        eprintln!("skipped: QUOTA_0469_CELL names the cell (cl plan-0469's measurements)");
        return;
    };
    if let Ok(h) = std::env::var("QUOTA_0469_HOST") {
        HOST.store(h.parse().expect("QUOTA_0469_HOST: bytes"), Ordering::Relaxed);
    }
    let memory: Option<u64> = std::env::var("QUOTA_0469_CEILING").ok().map(|c| c.parse().expect("QUOTA_0469_CEILING: bytes"));
    let deadline = std::env::var("QUOTA_0469_DEADLINE_MS").ok().map(|d| Duration::from_millis(d.parse().expect("QUOTA_0469_DEADLINE_MS: ms")));
    let quota = Quota { memory, deadline, ..Quota::default() };
    if let Some(k) = which.strip_prefix('L') {
        let only: Option<usize> = k.parse().ok();
        for (i, (name, prolog, call)) in CANDIDATES.iter().enumerate() {
            if only.is_some_and(|k| k != i + 1) {
                continue;
            }
            let (r0, t0) = best(&format!("{prolog} count($in)"));
            let (r1, t1) = best(&format!("{prolog} {call}"));
            println!("L{} {name}\tinput {:.3} ms ({})\twith the call {:.3} ms\tthe call {:.3} ms\t{}", i + 1, t0.as_secs_f64() * 1e3, shown(&r0), t1.as_secs_f64() * 1e3, (t1.saturating_sub(t0)).as_secs_f64() * 1e3, shown(&r1));
        }
        return;
    }
    let (name, text) = match h_cell(&which) {
        Some((name, prolog, call)) => (name, format!("declare namespace bin = 'http://expath.org/ns/binary'; {prolog} {call}")),
        None => d_cell(&which).unwrap_or_else(|| panic!("no cell {which}")),
    };
    let (r, t) = timed(&text, quota);
    println!("{which} {name}\tceiling {memory:?} deadline {deadline:?}\t{}\t{:.3} ms", shown(&r), t.as_secs_f64() * 1e3);
}

/// The C ROWS (decision 751): each C builtin over an input of at most a
/// mebibyte, whose one call holds several times a ceiling of 4 MiB:
/// refused under it, naming the builtin; answering under none.
const C_ROWS: &[(&str, &str, &str, &str)] = &[
    ("fn:parse-xml", concat!("declare variable $in := string-join(('<r>', ", thousands!("<a/>", 50), ", '</r>'));"), "count(parse-xml($in)/r/a)", "50000"),
    ("fn:parse-xml-fragment", concat!("declare variable $in := ", thousands!("<a/>", 50), ";"), "count(parse-xml-fragment($in)/a)", "50000"),
    ("fn:parse-json", concat!("declare variable $in := string-join(('[', ", thousands!("0,", 100), ", '0]'));"), "array:size(parse-json($in))", "100001"),
    ("fn:json-to-xml", concat!("declare variable $in := string-join(('[', ", thousands!("0,", 100), ", '0]'));"), "count(json-to-xml($in)/*/*)", "100001"),
    ("fn:xml-to-json", concat!("declare variable $in := ", thousands!("\"", 500), ";"), "string-length(xml-to-json(<string xmlns='http://www.w3.org/2005/xpath-functions'>{$in}</string>))", "1000002"),
    ("fn:normalize-unicode", concat!("declare variable $in := ", thousands!("&#xFDFA;", 100), ";"), "string-length(normalize-unicode($in, 'NFKD'))", "1800000"),
    ("fn:collation-key", concat!("declare variable $in := ", thousands!("x", 300), ";"), "exists(collation-key($in, 'http://www.w3.org/2013/collation/UCA'))", "true"),
    ("a node's string value", concat!("declare variable $in := string-join((replicate('<a>', 200), ", thousands!("x", 100), ", replicate('</a>', 200)));"), "count(data(parse-xml($in)//a))", "200"),
    ("an axis step", "declare variable $in := string-join((replicate('<a>', 1000), replicate('</a>', 1000)));", "count(parse-xml($in)//a//a)", "999"),
    ("bin:pad-left", "declare variable $n external := 10000000;", "bin:length(bin:pad-left(xs:hexBinary('00'), $n))", "10000001"),
    ("bin:pad-right", "declare variable $n external := 10000000;", "bin:length(bin:pad-right(xs:hexBinary('00'), $n))", "10000001"),
    ("bin:to-octets", concat!("declare variable $in := xs:hexBinary(", thousands!("00", 200), ");"), "count(bin:to-octets($in))", "200000"),
];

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

fn text_of(prolog: &str, call: &str) -> String {
    format!("declare namespace bin = 'http://expath.org/ns/binary'; {prolog} {call}")
}

#[test]
fn each_c_builtin_asks_before_it_allocates() {
    let mut wrong = Vec::new();
    for (name, prolog, call, value) in C_ROWS {
        let text = text_of(prolog, call);
        let refused = evaluate(&text, true, Quota { memory: Some(4 << 20), ..Quota::default() });
        let want = format!("XPDY0130 quota-memory: {name} asks for ");
        if !matches!(&refused, Err(m) if m.starts_with(&want)) {
            wrong.push(format!("{name} under 4 MiB: {:.200}", shown(&refused)));
        }
        let answered = evaluate(&text, true, Quota::default());
        if answered.as_deref() != Ok(*value) {
            wrong.push(format!("{name} under none: {:.200}", shown(&answered)));
        }
    }
    assert!(wrong.is_empty(), "{} of {} rows:\n{}", wrong.len(), C_ROWS.len(), wrong.join("\n"));
}

/// The D ROWS (decision 752): each long builtin of the census over an
/// input built by calls that are not long, its one call running for at
/// least 100 ms in a debug build with no limit, under a deadline past
/// the row's own setup (twice the time its input alone takes, and 10 ms,
/// at least 20 ms): refused inside the call, naming the builtin.
const D_ROWS: &[(&str, &str, &str)] = &[
    ("fn:sort", "declare variable $n external := 80000; declare variable $in := reverse(1 to $n);", "count(sort($in))"),
    ("array:sort", "declare variable $n external := 80000; declare variable $in := array{reverse(1 to $n)};", "array:size(array:sort($in))"),
    ("fn:distinct-values", "declare variable $n external := 200000; declare variable $in := 1 to $n;", "count(distinct-values($in))"),
    ("fn:deep-equal", "declare variable $n external := 30000; declare variable $in := replicate('abcdefgh', $n);", "deep-equal($in, $in, 'http://www.w3.org/2013/collation/UCA')"),
    ("fn:all-equal", "declare variable $n external := 400000; declare variable $in := replicate(1, $n);", "all-equal($in)"),
    ("fn:replace", concat!("declare variable $n external := 300; declare variable $in := ", thousands_n!("x"), ";"), "string-length(replace($in, 'x', 'y'))"),
    ("fn:tokenize", concat!("declare variable $n external := 300; declare variable $in := ", thousands_n!(","), ";"), "count(tokenize($in, ','))"),
    ("fn:analyze-string", concat!("declare variable $n external := 100; declare variable $in := ", thousands_n!("x"), ";"), "count(analyze-string($in, 'x')/*)"),
    ("fn:serialize", "declare variable $n external := 30000; declare variable $in := 1 to $n;", "string-length(serialize($in))"),
    ("fn:parse-xml", concat!("declare variable $n external := 200; declare variable $in := string-join(('<r>', ", thousands_n!("<a/>"), ", '</r>'));"), "count(parse-xml($in)/r/a)"),
    ("fn:parse-xml-fragment", concat!("declare variable $n external := 200; declare variable $in := ", thousands_n!("<a/>"), ";"), "count(parse-xml-fragment($in)/a)"),
    ("fn:parse-json", concat!("declare variable $n external := 1200; declare variable $in := string-join(('[', ", thousands_n!("0,"), ", '0]'));"), "array:size(parse-json($in))"),
    ("fn:json-to-xml", concat!("declare variable $n external := 100; declare variable $in := string-join(('[', ", thousands_n!("0,"), ", '0]'));"), "count(json-to-xml($in)/*/*)"),
    ("fn:xml-to-json", concat!("declare variable $n external := 10000; declare variable $in := ", thousands_n!("\""), ";"), "string-length(xml-to-json(<string xmlns='http://www.w3.org/2005/xpath-functions'>{$in}</string>))"),
    ("fn:normalize-unicode", concat!("declare variable $n external := 40; declare variable $in := ", thousands_n!("&#xFDFA;"), ";"), "string-length(normalize-unicode($in, 'NFKD'))"),
    ("fn:collation-key", concat!("declare variable $n external := 500; declare variable $in := ", thousands_n!("x"), ";"), "exists(collation-key($in, 'http://www.w3.org/2013/collation/UCA'))"),
    ("an axis step", "declare variable $n external := 1000; declare variable $in := parse-xml(string-join((replicate('<a>', $n), replicate('</a>', $n))));", "count($in//a//a)"),
    ("fn:contains", concat!("declare variable $n external := 600; declare variable $in := ", thousands_n!("x"), ";"), "contains($in, 'y', 'http://www.w3.org/2013/collation/UCA')"),
    ("fn:compare", concat!("declare variable $n external := 340; declare variable $in := ", thousands_n!("x"), ";"), "compare($in, $in || 'y', 'http://www.w3.org/2013/collation/UCA')"),
    ("fn:substring-before", concat!("declare variable $n external := 600; declare variable $in := ", thousands_n!("x"), ";"), "string-length(substring-before($in, 'y', 'http://www.w3.org/2013/collation/UCA'))"),
    ("fn:graphemes", concat!("declare variable $n external := 600; declare variable $in := ", thousands_n!("x"), ";"), "count(graphemes($in))"),
    ("fn:characters", concat!("declare variable $n external := 1200; declare variable $in := ", thousands_n!("x"), ";"), "count(characters($in))"),
    ("fn:upper-case", concat!("declare variable $n external := 1400; declare variable $in := ", thousands_n!("x"), ";"), "string-length(upper-case($in))"),
    ("fn:lower-case", concat!("declare variable $n external := 1400; declare variable $in := ", thousands_n!("X"), ";"), "string-length(lower-case($in))"),
    ("fn:translate", concat!("declare variable $n external := 5000; declare variable $in := ", thousands_n!("x"), ";"), "string-length(translate($in, 'x', 'y'))"),
    ("fn:innermost", "declare variable $n external := 3000; declare variable $in := parse-xml(string-join(('<r>', replicate('<a/>', $n), '</r>')));", "count(innermost($in//node()))"),
    ("a general comparison", "declare variable $n external := 1500; declare variable $in := 1 to $n;", "$in = (for $i in $in return -$i)"),
    ("fn:duplicate-values", "declare variable $n external := 200000; declare variable $in := 1 to $n;", "count(duplicate-values($in))"),
    ("fn:all-different", "declare variable $n external := 200000; declare variable $in := 1 to $n;", "all-different($in)"),
];

#[test]
fn each_long_builtin_reads_the_deadline() {
    let mut wrong = Vec::new();
    for (name, prolog, call) in D_ROWS {
        // a row finished before its deadline is tried again with four
        // times its work, to 64 (scaled)
        let mut k = 1;
        let r = loop {
            let prolog = scaled(prolog, k);
            let (_, setup) = timed(&text_of(&prolog, "count($in)"), Quota::default());
            let deadline = (2 * setup + Duration::from_millis(10)).max(Duration::from_millis(20));
            let r = evaluate(&text_of(&prolog, call), true, Quota { deadline: Some(deadline), ..Quota::default() });
            if r.is_err() || k == 64 {
                break r;
            }
            k *= 4;
        };
        let want = format!("XPDY0130 quota-deadline: {name} ");
        if !matches!(&r, Err(m) if m.starts_with(&want)) {
            wrong.push(format!("{name}: {:.200}", shown(&r)));
        }
    }
    assert!(wrong.is_empty(), "{} of {} rows:\n{}", wrong.len(), D_ROWS.len(), wrong.join("\n"));
}

#[test]
fn a_caught_deadline_is_still_refused() {
    // the catch clause's own step is refused: the meter remembers a
    // deadline's refusal from inside a builtin as it does a ceiling's — the
    // input external, so the meter's own read at its first step has not
    // refused before fn:sort runs
    let prolog = "declare variable $n external := 80000; declare variable $in := reverse(1 to $n);";
    let (_, setup) = timed(&text_of(prolog, "count($in)"), Quota::default());
    let deadline = (2 * setup + Duration::from_millis(10)).max(Duration::from_millis(20));
    let r = evaluate(&text_of(prolog, "try { count(sort($in)) } catch * { 'caught' }"), true, Quota { deadline: Some(deadline), ..Quota::default() });
    assert!(matches!(&r, Err(m) if m.starts_with("XPDY0130 quota-deadline: ")), "{r:?}");
}

#[test]
fn no_deadline_is_held_by_default() {
    assert_eq!(Quota::default().deadline, None);
    assert_eq!(xdm::metered::held(), None);
    assert_eq!(xdm::metered::deadline_held(), None);
}

#[test]
fn an_inner_deadline_never_loosens_an_outer_one() {
    use weft_xpath_ir::ctx::Meter;
    let outer = Meter::default();
    outer.arm(Quota { deadline: Some(Duration::from_millis(50)), ..Quota::default() }).unwrap();
    let held = xdm::metered::deadline_held().expect("the outer deadline held");
    {
        let looser = Meter::default();
        looser.arm(Quota { deadline: Some(Duration::from_secs(3600)), ..Quota::default() }).unwrap();
        assert_eq!(xdm::metered::deadline_held(), Some(held));
    }
    {
        let tighter = Meter::default();
        tighter.arm(Quota { deadline: Some(Duration::ZERO), ..Quota::default() }).unwrap();
        assert!(xdm::metered::deadline_held().unwrap() < held);
    }
    assert_eq!(xdm::metered::deadline_held(), Some(held));
    drop(outer);
    assert_eq!(xdm::metered::deadline_held(), None);
}

/// The D rows' calls timed under none in this build (an instrument: the
/// rows' sizes and deadline are chosen from it).
#[test]
#[ignore = "an instrument: cargo test --test meter_0469 -- --ignored d_rows_timed"]
fn d_rows_timed() {
    for (name, prolog, call) in D_ROWS {
        let (r0, t0) = timed(&text_of(prolog, "count($in)"), Quota::default());
        let (r1, t1) = timed(&text_of(prolog, call), Quota::default());
        println!("{name}\tinput {:.1} ms\twith the call {:.1} ms\t{} {}", t0.as_secs_f64() * 1e3, t1.as_secs_f64() * 1e3, shown(&r0), shown(&r1));
    }
}
