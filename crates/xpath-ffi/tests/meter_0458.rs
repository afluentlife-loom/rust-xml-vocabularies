//! cl plan-0458 (decision 735; cl plan-0445 F4 and R2): a builtin that
//! allocates in proportion to its input asks the evaluation's memory
//! ceiling for its bytes BEFORE it allocates, so one call past the ceiling
//! is a [`XPathError::Quota`] naming quota-memory and the builtin, not an
//! allocation the next read of the heap finds after the fact — or the
//! host's allocation failure. One ROW per builtin of the census (the
//! record's s1-census.txt), each a host XPath 4.0 text whose input is a
//! constant (folded when the text is compiled, outside the evaluation's
//! ceiling) or a range the evaluation builds, the call made dynamic by an
//! external variable so the planner cannot fold it; each row's ceiling is
//! one its input stays under and its call does not. Under none every row
//! answers its value; under its ceiling every row is refused, its own
//! builtin named. Few steps each, so the heap's every-1,024-steps read is
//! not what refuses it.

use xpath_ffi::{Item, LanguageVersion, Limits, StaticContext, Variable, XPath, XPathError};

/// An item's size: a sequence's cost per item.
const ITEM: usize = std::mem::size_of::<xdm::rt::Item>();
/// The ceiling of the rows over strings built at compile time (their input
/// costs the evaluation nothing).
const STR: u64 = 512 << 10;
/// The ceiling of the rows over a range the evaluation builds (the range
/// itself held under it).
const SEQ: u64 = 1 << 20;
/// The ceiling of the rows over an array of 15,000 members the evaluation
/// parses: half as much again as the array holds (its members and their
/// items, whose sizes are the target's), and a little for the parse.
const ARR: u64 = (15_000 * (std::mem::size_of::<xdm::rt::Seq>() + ITEM) * 3 / 2 + (64 << 10)) as u64;
/// What the rows' map of 3,000 entries holds as map:put counts it (its
/// entries and their one-item values, whose sizes are the target's).
const MAP_BYTES: usize = 3000 * (std::mem::size_of::<(xdm::AtomicValue, xdm::rt::Seq)>() + ITEM);
/// The ceiling of the rows over a map the evaluation parses: twice what the
/// map holds, past the parse's own peak, which fn:parse-json asks for
/// since cl plan-0469 (640 KiB held the map and passed the parse
/// silently), and short of the map held and a copy's ask.
const MAP: u64 = (2 * MAP_BYTES) as u64;

/// A thousand-character string, and 600,000, 100,000 and 20,000.
const K: &str = "string-join(replicate('x', 1000))";
fn s(k: usize) -> String {
    format!("string-join(replicate({K}, {k}))")
}

struct Row {
    name: &'static str,
    text: String,
    ceiling: u64,
    expect: String,
}

/// N, the range length whose items take about 60% of SEQ.
fn n() -> i64 {
    (SEQ as usize * 6 / 10 / ITEM) as i64
}

fn rows() -> Vec<Row> {
    let n = n();
    let s600 = s(600);
    let s100 = s(100);
    let s20 = s(20);
    let commas = "string-join(replicate(string-join(replicate(',', 1000)), 20))";
    let spaces = "string-join(replicate(string-join(replicate(' ', 1000)), 200))";
    let e_acute = "string-join(replicate(string-join(replicate('é', 1000)), 100))";
    // a map of 3,000 entries parsed in one step from a constant text (a
    // map's put is linear in its entries, so not 15,000)
    let m3 = "parse-json(('{' || string-join((1 to 3000) ! ('\"' || . || '\":0'), ',') || '}')[$one])";
    // an array of 15,000 members parsed in one step (a constant array is
    // not folded: the planner keeps atomic values only)
    let a15 = "parse-json(('[' || string-join((1 to 15000) ! string(.), ',') || ']')[$one])";
    let row = |name, text: String, ceiling, expect: &dyn ToString| Row { name, text, ceiling, expect: expect.to_string() };
    vec![
        // (A) the amplifiers
        row("to", "count(1 to $m)".into(), SEQ, &(2 * n)),
        row("fn:replicate", "count(replicate($one, $m))".into(), SEQ, &(2 * n)),
        row("fn:string-join", format!("string-length(string-join(replicate({K}, $a), $sep))"), STR, &600000),
        row("fn:characters", format!("count(characters(({s20})[$one]))"), STR, &20000),
        row("fn:graphemes", format!("count(graphemes(({s20})[$one]))"), STR, &20000),
        row("fn:string-to-codepoints", format!("count(string-to-codepoints(({s20})[$one]))"), STR, &20000),
        row("fn:tokenize", format!("count(tokenize(({commas})[$one], ','))"), STR, &20001),
        row("fn:replace", format!("string-length(replace(({K})[$one], 'x', {K}))"), STR, &1000000),
        row("fn:analyze-string", format!("count(analyze-string(({s100})[$one], 'x')/*)"), STR, &100000),
        row("fn:serialize", format!("string-length(serialize(replicate({K}, $a)))"), STR, &600599),
        row("fn:upper-case", format!("string-length(upper-case(({s600})[$one]))"), STR, &600000),
        row("fn:lower-case", format!("string-length(lower-case(({s600})[$one]))"), STR, &600000),
        row("fn:encode-for-uri", format!("string-length(encode-for-uri(({spaces})[$one]))"), STR, &600000),
        row("fn:iri-to-uri", format!("string-length(iri-to-uri(({spaces})[$one]))"), STR, &600000),
        row("fn:escape-html-uri", format!("string-length(escape-html-uri(({e_acute})[$one]))"), STR, &600000),
        row("array{}", "array:size(array { 1 to $n })".into(), SEQ, &n),
        // (B) the copies
        row("fn:concat", format!("string-length(concat({s600}, $y))"), STR, &600001),
        row("||", format!("string-length({s600} || $y)"), STR, &600001),
        // its input, 48 bytes an item, is held; its result, a byte or so a
        // codepoint, takes the ceiling between the two
        row("fn:codepoints-to-string", "string-length(codepoints-to-string(replicate(120, $b)))".into(), (100_000 * ITEM + 200_000) as u64, &100000),
        row("fn:translate", format!("string-length(translate({s600}, 'x', $y))"), STR, &600000),
        row("fn:normalize-space", format!("string-length(normalize-space(({s600})[$one]))"), STR, &600000),
        row("fn:substring", format!("string-length(substring({s600}, $one))"), STR, &600000),
        row("fn:substring-before", format!("string-length(substring-before(({s600}) || 'y', $y))"), STR, &600000),
        row("fn:substring-after", format!("string-length(substring-after('y' || ({s600}), $y))"), STR, &600000),
        row("fn:substring-before-last", format!("string-length(substring-before-last(({s600}) || 'y', $y))"), STR, &600000),
        row("fn:substring-after-last", format!("string-length(substring-after-last('y' || ({s600}), $y))"), STR, &600000),
        row("fn:trim-space", format!("string-length(trim-space(({s600})[$one]))"), STR, &600000),
        row("fn:reverse", "count(reverse(1 to $n))".into(), SEQ, &n),
        row("fn:tail", "count(tail(1 to $n))".into(), SEQ, &(n - 1)),
        row("fn:subsequence", "count(subsequence(1 to $n, 2))".into(), SEQ, &(n - 1)),
        row("fn:remove", "count(remove(1 to $n, 1))".into(), SEQ, &(n - 1)),
        row("fn:insert-before", "count(insert-before(1 to $n, 1, 0))".into(), SEQ, &(n + 1)),
        row("fn:slice", "count(slice(1 to $n, 2))".into(), SEQ, &(n - 1)),
        row("fn:items-at", "count(items-at((1, 2, 3), replicate($one, $n)))".into(), SEQ, &n),
        row("fn:sort", "count(sort(1 to $n))".into(), SEQ, &n),
        row("fn:distinct-values", "count(distinct-values(1 to $n))".into(), SEQ, &n),
        row("fn:duplicate-values", "count(duplicate-values(1 to $n))".into(), SEQ, &0),
        row("fn:index-of", "count(index-of(replicate($one, $n), 1))".into(), SEQ, &n),
        row("fn:data", "count(data(1 to $n))".into(), SEQ, &n),
        row("fn:unordered", "count(unordered(1 to $n))".into(), SEQ, &n),
        row("fn:trace", "count(trace(1 to $n, 'plan-0458'))".into(), SEQ, &n),
        row("map:put", format!("map:size(map:put({m3}, $y, 0))"), MAP, &3001),
        row("map:remove", format!("map:size(map:remove({m3}, '1'))"), MAP, &2999),
        row("map:merge", format!("map:size(map:merge(({m3}, map {{ $y: 0 }})))"), MAP, &3001),
        // its ask a key per entry, less than a copy's — but past the map
        // held and the parse's peak: twice what the map's entries hold, as
        // its neighbours (nine fifths until cl plan-0615, whose index of the
        // map's keys raised the parse's peak from 813,574 to 867,192 bytes,
        // past 864,000; the map held and map:keys's ask stay over MAP)
        row("map:keys", format!("count(map:keys({m3}))"), MAP, &3000),
        row("array:put", format!("array:size(array:put({a15}, $one, 0))"), ARR, &15000),
        row("array:append", format!("array:size(array:append({a15}, $one))"), ARR, &15001),
        row("array:tail", format!("array:size(array:tail(({a15})[$one]))"), ARR, &14999),
        row("array:reverse", format!("array:size(array:reverse(({a15})[$one]))"), ARR, &15000),
        row("array:subarray", format!("array:size(array:subarray({a15}, $one))"), ARR, &15000),
        row("array:remove", format!("array:size(array:remove({a15}, $one))"), ARR, &14999),
        row("array:insert-before", format!("array:size(array:insert-before({a15}, $one, 0))"), ARR, &15001),
        // two arrays parsed, each under the ceiling since fn:parse-json asks
        // (cl plan-0469)
        row("array:join", format!("array:size(array:join(({a15}, ({a15})[$one])))"), 2 * ARR, &30000),
        row("array:flatten", format!("count(array:flatten(({a15})[$one]))"), ARR, &15000),
        row("array:slice", format!("array:size(array:slice(({a15})[$one], 2))"), ARR, &14999),
        row("array:sort", format!("array:size(array:sort(({a15})[$one]))"), ARR, &15000),
    ]
}

fn compiled(text: &str) -> std::sync::Arc<XPath> {
    let sc = StaticContext::new();
    sc.set_language_version(LanguageVersion::Xpath40);
    for v in ["one", "n", "m", "a", "b", "y", "sep"] {
        sc.declare_variable(v.into()).unwrap();
    }
    XPath::compile(text.into(), sc).unwrap_or_else(|e| panic!("{text}: {e:?}"))
}

fn variables() -> Vec<Variable> {
    let int = |name: &str, value: i64| Variable { name: name.into(), value: vec![Item::Integer { value, type_name: String::new() }] };
    let string = |name: &str, value: &str| Variable { name: name.into(), value: vec![Item::String { value: value.into(), type_name: String::new() }] };
    vec![int("one", 1), int("n", n()), int("m", 2 * n()), int("a", 600), int("b", 100_000), string("y", "y"), string("sep", "")]
}

fn shown(r: &Result<Vec<Item>, XPathError>) -> String {
    match r {
        Ok(v) => match v.as_slice() {
            [Item::Integer { value, .. }] => value.to_string(),
            other => format!("{other:.80?}"),
        },
        Err(XPathError::Quota { message, .. }) => format!("{message:.160}"),
        Err(e) => format!("error {e:.160?}"),
    }
}

#[test]
fn every_row_answers_as_before_under_none() {
    let mut wrong = Vec::new();
    for r in rows() {
        let got = shown(&compiled(&r.text).evaluate_limited(None, variables(), Limits::default()));
        println!("ROW none\t{}\t{got}", r.name);
        if got != r.expect {
            wrong.push(format!("{}: {got}, not {}", r.name, r.expect));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn every_row_is_refused_by_name_under_its_ceiling() {
    let mut wrong = Vec::new();
    for r in rows() {
        let res = compiled(&r.text).evaluate_limited(None, variables(), Limits { memory_bytes: Some(r.ceiling), ..Limits::default() });
        let got = shown(&res);
        println!("ROW ceiling {}\t{}\t{got}", r.ceiling, r.name);
        let named = match &res {
            Err(XPathError::Quota { code, quota, message }) => code == "XPDY0130" && quota == "quota-memory" && message.starts_with(&format!("quota-memory: {} asks for ", r.name)),
            _ => false,
        };
        if !named {
            wrong.push(format!("{}: {got}", r.name));
        }
    }
    assert!(wrong.is_empty(), "{} of {} rows not refused by their own name: {wrong:#?}", wrong.len(), rows().len());
}

#[test]
fn no_limit_is_set_by_default() {
    // decision 734: a device's limits are set by its host, only after the
    // port's bands are run on that device; the library sets none
    assert_eq!(Limits::default(), Limits { steps: None, deadline_ms: None, memory_bytes: None });
}

#[test]
fn a_folded_constant_is_held_to_a_ceiling_of_its_own() {
    // compiled outside any evaluation: the fold's own ceiling abandons it
    // (a million items, past 16 MiB on a 32-bit target too), and the
    // evaluation's ceiling refuses it by name
    let x = compiled("count(replicate('x', 1000000))");
    let r = x.evaluate_limited(None, variables(), Limits { memory_bytes: Some(1 << 20), ..Limits::default() });
    assert!(matches!(&r, Err(XPathError::Quota { message, .. }) if message.starts_with("quota-memory: fn:replicate asks for ")), "{}", shown(&r));
    assert_eq!(shown(&x.evaluate_limited(None, variables(), Limits::default())), "1000000");
}
