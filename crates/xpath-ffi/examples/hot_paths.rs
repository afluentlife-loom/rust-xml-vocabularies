//! cl plan-0600 (decision 1013): host XPath on the expressions of
//! XT-Speedo's pathological cases (cl plan-0592's s2-gap.txt), through this
//! library's API as a host calls it.
//!
//!   cargo run --release -p weft-xpath-ffi --example hot_paths -- DATA RUNS [NAME]
//!
//! DATA is XT-Speedo's data directory (the CL tree's corpus cache,
//! xt-speedo-*/data). Each case is compiled once and evaluated RUNS times;
//! one row on stdout per case: the name, the status, the best evaluation's
//! ms, its bytes allocated and allocations (xdm::metered::allocated, the
//! library's own allocator, on the caller's thread: the kernel's lock is
//! held, so the evaluation runs in place), then the result's first item.
use std::sync::Arc;
use std::time::Instant;
use xpath_ffi::{Document, Item, StaticContext, Variable, XPath};

struct Case {
    name: &'static str,
    /// The source document under DATA, or none (the focus absent).
    source: Option<&'static str>,
    /// A text file under DATA bound to $t, or none.
    text: Option<&'static str>,
    /// $n, or none.
    n: Option<i64>,
    expr: &'static str,
}

const CASES: &[Case] = &[
    // micro-subscripting: $x[$i] in a loop (H1)
    Case { name: "subscripting-20000", source: None, text: None, n: Some(20_000), expr: "let $x := for $i in 1 to $n return 1 return sum(for $i in 1 to $n return $x[$i][1])" },
    Case { name: "subscripting-40000", source: None, text: None, n: Some(40_000), expr: "let $x := for $i in 1 to $n return 1 return sum(for $i in 1 to $n return $x[$i][1])" },
    // regex-tokenize1-1: the text's lines, each line's words (H2)
    Case { name: "tokenize1-1", source: None, text: Some("regex-tests/xmark1.txt"), n: None, expr: "sum(tokenize($t, '\\n') ! count(tokenize(., '\\w+')))" },
    // regex-tokenize2-1: the items that have a payment, each payment's types (H2)
    Case { name: "tokenize2-1", source: Some("xmark-tests/xmark1.xml"), text: None, n: None, expr: "count(//item[//payment] ! tokenize(.//payment, ',\\s*'))" },
    // xsltmark-dbonerow's rows, as a path (its pattern is XSLT's alone, H3)
    Case { name: "dbonerow", source: Some("xsltmark-tests/db10000.xml"), text: None, n: None, expr: "count(//row[id='0432'])" },
    // map-wordmap1-1's grouping keys (H4)
    Case { name: "wordmap1-1", source: Some("xmark-tests/xmark1.xml"), text: None, n: None, expr: "count(distinct-values(//* ! tokenize(., '\\W+')[. != '']))" },
];

fn first(v: &[Item]) -> String {
    match v.first() {
        None => "()".into(),
        Some(Item::Integer { value, .. }) => value.to_string(),
        Some(Item::Double { value }) => value.to_string(),
        Some(Item::String { value, .. }) => value.chars().take(40).collect(),
        Some(other) => format!("{other:?}").chars().take(40).collect(),
    }
}

fn one(data: &str, runs: usize, c: &Case) -> String {
    let sc = StaticContext::new();
    let mut vars: Vec<Variable> = Vec::new();
    if c.n.is_some() {
        sc.declare_variable("n".into()).expect("$n");
    }
    if c.text.is_some() {
        sc.declare_variable("t".into()).expect("$t");
    }
    let xp = match XPath::compile(c.expr.into(), Arc::clone(&sc)) {
        Ok(x) => x,
        Err(e) => return format!("{}\terror\t{e}", c.name),
    };
    if let Some(n) = c.n {
        vars.push(Variable { name: "n".into(), value: vec![Item::Integer { value: n, type_name: "xs:integer".into() }] });
    }
    if let Some(t) = c.text {
        let s = std::fs::read_to_string(format!("{data}/{t}")).expect("the text");
        vars.push(Variable { name: "t".into(), value: vec![Item::String { value: s, type_name: "xs:string".into() }] });
    }
    let doc = c.source.map(|s| Document::parse(std::fs::read_to_string(format!("{data}/{s}")).expect("the source")).expect("well-formed"));
    let mut best: Option<(f64, u64, u64)> = None;
    let mut answer = String::new();
    for _ in 0..runs {
        let vars = vars.clone();
        let ((b0, n0), t0) = (xdm::metered::allocated(), Instant::now());
        let r = match &doc {
            Some(d) => xp.evaluate_document(Arc::clone(d), vars),
            None => xp.evaluate(None, vars),
        };
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let (b1, n1) = xdm::metered::allocated();
        match r {
            Ok(v) => answer = first(&v),
            Err(e) => return format!("{}\terror\t{e}", c.name),
        }
        if best.map_or(true, |b| ms < b.0) {
            best = Some((ms, b1 - b0, n1 - n0));
        }
    }
    let (ms, b, n) = best.expect("a run");
    format!("{}\tok\t{ms:.2}\t{b}\t{n}\t{answer}", c.name)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (data, runs, only) = (a[1].clone(), a[2].parse::<usize>().unwrap(), a.get(3).cloned());
    let t = std::thread::Builder::new().stack_size(xpath_ffi::STACK).spawn(move || {
        // held: every compile, parse and evaluation runs on this thread
        let _held = xpath_ffi::kernel::lock();
        for c in CASES.iter().filter(|c| only.as_deref().map_or(true, |o| o == c.name)) {
            println!("{}", one(&data, runs, c));
        }
    });
    t.expect("a thread").join().expect("the cases");
}
