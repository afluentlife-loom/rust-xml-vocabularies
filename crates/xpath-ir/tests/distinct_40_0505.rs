//! cl plan-0505 (decision 823): fn:distinct-values under 4.0 judged by
//! F&O 4.0's equality (spec:fn-40#func-distinct-values “fn:distinct-values”: numbers by their
//! exact decimal values, xs:hexBinary and xs:base64Binary mutually
//! comparable, the collation applied), fn:duplicate-values with it, the CL
//! engine the reference cell by cell; 3.1 unchanged. V1-V11 are cl
//! plan-0474's texts, W1-W14 this plan's. DISTINCT_0505_CELLS set prints
//! every cell's three answers (the record's measurements); the PINS run in
//! every tier.

use weft_xpath_ir::ctx::Quota;
use weft_xpath_ir::xquery::evaluate_text_message_limited_with_binary as evaluate;

/// Each cell's name and the arguments its calls are given.
const CELLS: &[(&str, &str)] = &[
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
    ("W1 binaries mixed", "(xs:hexBinary('0A'), xs:base64Binary('Cg=='), xs:hexBinary('0B'))"),
    ("W2 zeros across types", "(xs:float('-0'), 0.0, -0e0, 0)"),
    ("W3 infinities", "(xs:float('INF'), xs:double('INF'), xs:float('-INF'), xs:double('-INF'))"),
    ("W4 a float exactly a decimal", "(xs:float('0.5'), 0.5, 0.5e0)"),
    ("W5 a float past 2^24", "(16777217, xs:float('16777216'), 16777216)"),
    ("W6 a decimal, a double, a float", "(1.2, 1.2e0, xs:float('1.2'))"),
    ("W7 dates with and without a timezone", "(xs:date('2024-01-01Z'), xs:date('2024-01-01'), xs:date('2024-01-01+01:00'))"),
    ("W8 times with and without a timezone", "(xs:time('12:00:00Z'), xs:time('12:00:00'), xs:time('13:00:00+01:00'))"),
    ("W9 the HTML ASCII collation", "('A', 'a', 'b', 'B'), 'http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive'"),
    ("W10 untyped and string under a collation", "(xs:untypedAtomic('a'), 'A', xs:anyURI('a')), 'http://www.w3.org/2013/collation/UCA?strength=primary'"),
    ("W11 the codepoint collation named", "('a', 'A', 'a'), 'http://www.w3.org/2005/xpath-functions/collation/codepoint'"),
    ("W12 an unsupported collation", "('a', 'A'), 'http://example.com/no-such-collation'"),
    ("W13 a string and a number", "('1', 1, xs:untypedAtomic('1'), 1e0)"),
    ("W14 NaN across float and double", "(xs:float('NaN'), xs:double('NaN'), 1, xs:float('NaN'))"),
];

/// The three calls each cell is asked under: the function and whether 4.0.
const CALLS: &[(&str, bool)] = &[("distinct-values", false), ("distinct-values", true), ("duplicate-values", true)];

/// A cell's answer under F: every item with its type, or the error's code.
fn answer(f: &str, args: &str, xp40: bool) -> String {
    let text = format!("string-join({f}({args}) ! (string(.) || ' as ' || (if (. instance of xs:double) then 'xs:double' else if (. instance of xs:float) then 'xs:float' else if (. instance of xs:integer) then 'xs:integer' else if (. instance of xs:decimal) then 'xs:decimal' else if (. instance of xs:dayTimeDuration) then 'xs:dayTimeDuration' else if (. instance of xs:yearMonthDuration) then 'xs:yearMonthDuration' else if (. instance of xs:untypedAtomic) then 'xs:untypedAtomic' else if (. instance of xs:anyURI) then 'xs:anyURI' else if (. instance of xs:hexBinary) then 'xs:hexBinary' else if (. instance of xs:base64Binary) then 'xs:base64Binary' else if (. instance of xs:string) then 'xs:string' else 'other')), '; ')");
    match evaluate(&text, xp40, Quota::default()) {
        Ok(v) => format!("value {v}"),
        Err(e) => format!("error {}", e.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("")),
    }
}

#[test]
fn cells() {
    if std::env::var("DISTINCT_0505_CELLS").is_err() {
        eprintln!("skipped: DISTINCT_0505_CELLS prints the cells (cl plan-0505's measurements)");
        return;
    }
    println!();
    for (name, args) in CELLS {
        for (f, xp40) in CALLS {
            println!("{name}\t{f} {}\t{}", if *xp40 { "4.0" } else { "3.1" }, answer(f, args, *xp40));
        }
    }
}

/// THE PINS (decision 823): each cell's three answers, the CL engine's
/// (cl plan-0505 S1, cold at f8cfb952) — V6, W9 and W10 under 3.1 too since
/// cl plan-0536 (decision 879: the collation applied under 3.1 as CL does;
/// until then pinned at this port's FOCH0002).
const PINS: &[(&str, &str, bool, &str)] = &[
    ("V1", "distinct-values", false, "value 1 as xs:integer"),
    ("V1", "distinct-values", true, "value 1 as xs:integer"),
    ("V1", "duplicate-values", true, "value 1 as xs:decimal"),
    ("V2", "distinct-values", false, "value NaN as xs:double"),
    ("V2", "distinct-values", true, "value NaN as xs:double"),
    ("V2", "duplicate-values", true, "value NaN as xs:float"),
    ("V3", "distinct-values", false, "value -0 as xs:double"),
    ("V3", "distinct-values", true, "value -0 as xs:double"),
    ("V3", "duplicate-values", true, "value 0 as xs:integer"),
    ("V4a", "distinct-values", false, "value 9007199254740993 as xs:integer; 9007199254740992 as xs:integer"),
    ("V4a", "distinct-values", true, "value 9007199254740993 as xs:integer; 9.007199254740992E15 as xs:double"),
    ("V4a", "duplicate-values", true, "value 9007199254740992 as xs:integer"),
    ("V4b", "distinct-values", false, "value 9.007199254740992E15 as xs:double"),
    ("V4b", "distinct-values", true, "value 9.007199254740992E15 as xs:double; 9007199254740993 as xs:integer"),
    ("V4b", "duplicate-values", true, "value 9007199254740992 as xs:integer"),
    ("V5", "distinct-values", false, "value 0.1 as xs:float; 0.1 as xs:double"),
    ("V5", "distinct-values", true, "value 0.1 as xs:float; 0.1 as xs:decimal; 0.1 as xs:double"),
    ("V5", "duplicate-values", true, "value "),
    ("V6", "distinct-values", false, "value a as xs:string; b as xs:string"),
    ("V6", "distinct-values", true, "value a as xs:string; b as xs:string"),
    ("V6", "duplicate-values", true, "value A as xs:string"),
    ("V7", "distinct-values", false, "value 2024-01-01T12:00:00Z as other"),
    ("V7", "distinct-values", true, "value 2024-01-01T12:00:00Z as other"),
    ("V7", "duplicate-values", true, "value 2024-01-01T13:00:00+01:00 as other"),
    ("V8", "distinct-values", false, "value PT1S as other; P0M as xs:yearMonthDuration"),
    ("V8", "distinct-values", true, "value PT1S as other; P0M as xs:yearMonthDuration"),
    ("V8", "duplicate-values", true, "value PT1S as xs:dayTimeDuration; PT0S as xs:dayTimeDuration"),
    ("V9", "distinct-values", false, "value a as xs:string; b as xs:string"),
    ("V9", "distinct-values", true, "value a as xs:string; b as xs:string"),
    ("V9", "duplicate-values", true, "value a as xs:untypedAtomic"),
    ("V10", "distinct-values", false, "value 2024Z as other; 2024+01:00 as other"),
    ("V10", "distinct-values", true, "value 2024Z as other; 2024+01:00 as other"),
    ("V10", "duplicate-values", true, "value 2024 as other"),
    ("V11", "distinct-values", false, "value p:a as other; 0A as xs:hexBinary; Cg== as xs:base64Binary"),
    ("V11", "distinct-values", true, "value p:a as other; 0A as xs:hexBinary"),
    ("V11", "duplicate-values", true, "value q:a as other; 0A as xs:hexBinary"),
    ("W1", "distinct-values", false, "value 0A as xs:hexBinary; Cg== as xs:base64Binary; 0B as xs:hexBinary"),
    ("W1", "distinct-values", true, "value 0A as xs:hexBinary; 0B as xs:hexBinary"),
    ("W1", "duplicate-values", true, "value Cg== as xs:base64Binary"),
    ("W2", "distinct-values", false, "value -0 as xs:float"),
    ("W2", "distinct-values", true, "value -0 as xs:float"),
    ("W2", "duplicate-values", true, "value 0 as xs:decimal"),
    ("W3", "distinct-values", false, "value INF as xs:float; -INF as xs:float"),
    ("W3", "distinct-values", true, "value INF as xs:float; -INF as xs:float"),
    ("W3", "duplicate-values", true, "value INF as xs:double; -INF as xs:double"),
    ("W4", "distinct-values", false, "value 0.5 as xs:float"),
    ("W4", "distinct-values", true, "value 0.5 as xs:float"),
    ("W4", "duplicate-values", true, "value 0.5 as xs:decimal"),
    ("W5", "distinct-values", false, "value 16777217 as xs:integer; 16777216 as xs:integer"),
    ("W5", "distinct-values", true, "value 16777217 as xs:integer; 1.6777216E7 as xs:float"),
    ("W5", "duplicate-values", true, "value 16777216 as xs:integer"),
    ("W6", "distinct-values", false, "value 1.2 as xs:decimal"),
    ("W6", "distinct-values", true, "value 1.2 as xs:decimal; 1.2 as xs:double; 1.2 as xs:float"),
    ("W6", "duplicate-values", true, "value "),
    ("W7", "distinct-values", false, "value 2024-01-01Z as other; 2024-01-01+01:00 as other"),
    ("W7", "distinct-values", true, "value 2024-01-01Z as other; 2024-01-01+01:00 as other"),
    ("W7", "duplicate-values", true, "value 2024-01-01 as other"),
    ("W8", "distinct-values", false, "value 12:00:00Z as other"),
    ("W8", "distinct-values", true, "value 12:00:00Z as other"),
    ("W8", "duplicate-values", true, "value 12:00:00 as other"),
    ("W9", "distinct-values", false, "value A as xs:string; b as xs:string"),
    ("W9", "distinct-values", true, "value A as xs:string; b as xs:string"),
    ("W9", "duplicate-values", true, "value a as xs:string; B as xs:string"),
    ("W10", "distinct-values", false, "value a as xs:untypedAtomic"),
    ("W10", "distinct-values", true, "value a as xs:untypedAtomic"),
    ("W10", "duplicate-values", true, "value A as xs:string"),
    ("W11", "distinct-values", false, "value a as xs:string; A as xs:string"),
    ("W11", "distinct-values", true, "value a as xs:string; A as xs:string"),
    ("W11", "duplicate-values", true, "value a as xs:string"),
    ("W12", "distinct-values", false, "error FOCH0002"),
    ("W12", "distinct-values", true, "error FOCH0002"),
    ("W12", "duplicate-values", true, "error FOCH0002"),
    ("W13", "distinct-values", false, "value 1 as xs:string; 1 as xs:integer"),
    ("W13", "distinct-values", true, "value 1 as xs:string; 1 as xs:integer"),
    ("W13", "duplicate-values", true, "value 1 as xs:untypedAtomic; 1 as xs:double"),
    ("W14", "distinct-values", false, "value NaN as xs:float; 1 as xs:integer"),
    ("W14", "distinct-values", true, "value NaN as xs:float; 1 as xs:integer"),
    ("W14", "duplicate-values", true, "value NaN as xs:double"),
];

#[test]
fn every_cell_is_the_cl_engines() {
    let mut wrong = Vec::new();
    for (cell, f, xp40, want) in PINS {
        let (_, args) = CELLS.iter().find(|(n, _)| n.split(' ').next() == Some(*cell)).expect("a cell");
        let got = answer(f, args, *xp40);
        if got != *want {
            wrong.push(format!("{cell} {f} {}: {got}, not {want}", if *xp40 { "4.0" } else { "3.1" }));
        }
    }
    assert_eq!(PINS.len(), CELLS.len() * CALLS.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
