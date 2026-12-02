//! xsl:sort (XSLT 3.0 §13), fn:key (§20.2) and xsl:number (§12) in the
//! kernel. Every expectation is the answer SaxonJ-HE 13.0 and the engine
//! agree on (probes of 2026-09-18, after the engine fixes of that day:
//! an absent key is NaN under data-type="number", key() is in document
//! order, xsl:number counts by expanded name and applies §12.2 to value=).

use weft_xdm::rt::{self, Focus, Item, Marker, NumberOptions, SortDataType, SortKey};
use weft_xdm::value::AtomicValue;
use weft_xdm::{Document, NodeKind, NodeRef};

fn s(v: &str) -> Item<'static> {
    Item::Atomic(AtomicValue::String(v.into(), weft_xdm::value::StrType::Str))
}

fn elements<'d>(doc: &'d Document, local: &str) -> Vec<NodeRef<'d>> {
    doc.root_ref()
        .descendants()
        .into_iter()
        .filter(|n| n.kind() == NodeKind::Element && n.name().unwrap().local.as_ref() == local)
        .collect()
}

fn context_key<'d>(f: &Focus<'d>) -> weft_xdm::XdmResult<rt::Seq<'d>> {
    f.context()
}

fn attributes_key<'d>(f: &Focus<'d>) -> weft_xdm::XdmResult<rt::Seq<'d>> {
    Ok(f.node()?.attributes().map(Item::Node).collect())
}

fn texts(seq: &[Item<'_>]) -> Vec<String> {
    seq.iter().map(|i| i.string_value().unwrap()).collect()
}

// ---- sort -----------------------------------------------------------------

#[test]
fn by_type_is_codepoint_order_and_stable() {
    let seq = vec![s("B"), s("a"), s("A"), s("b"), s("a")];
    let key = context_key;
    let asc = rt::sort_items(seq.clone(), &[SortKey { key: &key, descending: false, data_type: SortDataType::ByType, first_item: false }]).unwrap();
    assert_eq!(texts(&asc), ["A", "B", "a", "a", "b"]);
    let desc = rt::sort_items(seq, &[SortKey { key: &key, descending: true, data_type: SortDataType::ByType, first_item: false }]).unwrap();
    assert_eq!(texts(&desc), ["b", "a", "a", "B", "A"]);
}

#[test]
fn number_makes_an_absent_key_nan_not_empty() {
    // s2 of the probe: @id = 10, 9, "x", 2, (absent), 10 → the two NaN keys
    // first in input order, then by value, ties in input order.
    let doc = Document::parse(r#"<r><x id="10">B</x><x id="9">a</x><x id="x">A</x><x id="2">b</x><x>c</x><x id="10">b2</x></r>"#).unwrap();
    let seq: rt::Seq<'_> = elements(&doc, "x").into_iter().map(Item::Node).collect();
    let key = attributes_key;
    let by_number = rt::sort_items(seq.clone(), &[SortKey { key: &key, descending: false, data_type: SortDataType::Number, first_item: false }]).unwrap();
    assert_eq!(texts(&by_number), ["A", "c", "b", "a", "B", "b2"]);
    // With no data-type the absent key is EMPTY and precedes everything.
    let by_type = rt::sort_items(seq, &[SortKey { key: &key, descending: false, data_type: SortDataType::ByType, first_item: false }]).unwrap();
    assert_eq!(texts(&by_type), ["c", "B", "b2", "b", "a", "A"]);
}

#[test]
fn a_key_of_several_items_is_xtte1020_unless_1_0() {
    let seq = vec![s("z"), s("y")];
    let two = |_: &Focus<'_>| -> weft_xdm::XdmResult<rt::Seq<'_>> { Ok(vec![s("b"), s("a")]) };
    let strict = rt::sort_items(seq.clone(), &[SortKey { key: &two, descending: false, data_type: SortDataType::ByType, first_item: false }]);
    assert_eq!(strict.unwrap_err().code, "XTTE1020");
    let compat = rt::sort_items(seq, &[SortKey { key: &two, descending: false, data_type: SortDataType::ByType, first_item: true }]).unwrap();
    assert_eq!(texts(&compat), ["z", "y"]);
}

#[test]
fn keys_that_cannot_be_ordered_are_xtde1030() {
    let seq = vec![s("a"), Item::Atomic(AtomicValue::Integer(1.into()))];
    let key = context_key;
    let r = rt::sort_items(seq, &[SortKey { key: &key, descending: false, data_type: SortDataType::ByType, first_item: false }]);
    assert_eq!(r.unwrap_err().code, "XTDE1030");
}

// ---- key ------------------------------------------------------------------

#[test]
fn key_answers_in_document_order_and_compares_by_type() {
    let doc = Document::parse(r#"<r><x id="1">p</x><x id="2">q</x><x id="1">s</x></r>"#).unwrap();
    let matches = |n: NodeRef<'_>| -> weft_xdm::XdmResult<bool> {
        Ok(n.kind() == NodeKind::Element && n.name().unwrap().local.as_ref() == "x")
    };
    let use_expr = attributes_key;
    let defs = [rt::KeyDef { matches: &matches, use_expr: &use_expr }];
    let focus = Focus::of_node(doc.root_ref());
    // k2: key('id', ('2','1')) — p q s, not q p s.
    let found = rt::key_lookup("Q{}id", &focus, &defs, &[s("2"), s("1")], None).unwrap();
    assert_eq!(texts(&found), ["p", "q", "s"]);
    // k4: the integer 1 is not the string "1".
    let none = rt::key_lookup("Q{}id", &focus, &defs, &[Item::Atomic(AtomicValue::Integer(1.into()))], None).unwrap();
    assert!(none.is_empty());
    // $top: its subtree only, itself included (SaxonJ-HE 13.0; the engine
    // since 2026-09-18 — before, the whole tree of $top).
    let g2 = elements(&doc, "x")[2];
    let within = rt::key_lookup("Q{}id", &focus, &defs, &[s("1")], Some(&[Item::Node(g2)])).unwrap();
    assert_eq!(texts(&within), ["s"]);
}

// ---- number ---------------------------------------------------------------

#[test]
fn value_follows_12_2() {
    let m = |v: Vec<Item<'static>>, compat: bool| rt::number_value_markers(&v, compat);
    let d = |x: f64| Item::Atomic(AtomicValue::Double(x));
    assert_eq!(m(vec![d(2.5)], false).unwrap(), [Marker::N(3)]);
    assert_eq!(m(vec![d(3.5)], false).unwrap(), [Marker::N(4)]);
    assert_eq!(m(vec![d(1.0), d(2.0), d(3.0)], false).unwrap(), [Marker::N(1), Marker::N(2), Marker::N(3)]);
    assert_eq!(m(vec![d(-1.0)], false).unwrap_err().code, "XTDE0980");
    assert_eq!(m(vec![s("x")], false).unwrap_err().code, "XTDE0980");
    // XSLT 1.0 behavior: the first item; NaN is formatted, not raised.
    assert_eq!(m(vec![d(1.0), d(2.0)], true).unwrap(), [Marker::N(1)]);
    assert_eq!(m(vec![], true).unwrap(), [Marker::NaN]);
}

const DOC: &str = r#"<doc xmlns:p="urn:p"><ch><t>A</t><s><t>B</t><t>C</t></s><p:t>N</p:t></ch><ch><t>D</t><s><t>E</t></s></ch></doc>"#;

fn numbered<'d>(doc: &'d Document, f: impl Fn(NodeRef<'d>) -> Vec<Marker>) -> Vec<Vec<Marker>> {
    doc.root_ref()
        .descendants()
        .into_iter()
        .filter(|n| n.kind() == NodeKind::Element && n.name().unwrap().local.as_ref() == "t")
        .map(f)
        .collect()
}

fn ns(v: &[&[u64]]) -> Vec<Vec<Marker>> {
    v.iter().map(|x| x.iter().map(|n| Marker::N(*n)).collect()).collect()
}

#[test]
fn single_counts_by_expanded_name() {
    // a: //t|//p:t → 1,1,2,1,1,1 (p:t is not a sibling `t`).
    let doc = Document::parse(DOC).unwrap();
    let got = numbered(&doc, |t| {
        let count = |n: NodeRef<'_>| -> weft_xdm::XdmResult<bool> { Ok(rt::same_kind_and_name(n, t)) };
        rt::number_single(t, &count, None).unwrap()
    });
    assert_eq!(got, ns(&[&[1], &[1], &[2], &[1], &[1], &[1]]));
}

#[test]
fn any_counts_the_preceding_and_restarts_at_from() {
    let doc = Document::parse(DOC).unwrap();
    let is = |n: NodeRef<'_>, local: &str| n.kind() == NodeKind::Element && n.name().unwrap().local.as_ref() == local;
    // b: level="any" over the unprefixed t → 1..5 (p:t not counted).
    let got = numbered(&doc, |t| {
        let count = |n: NodeRef<'_>| -> weft_xdm::XdmResult<bool> { Ok(rt::same_kind_and_name(n, t)) };
        rt::number_any(t, &count, None).unwrap()
    });
    let got: Vec<_> = got.into_iter().filter(|m| !m.is_empty()).collect();
    assert_eq!(got.len(), 6); // p:t counts itself as the first of ITS kind
    // d: level="any" from="ch" → 1,2,3,1,2 over the unprefixed t.
    let from = |n: NodeRef<'_>| -> weft_xdm::XdmResult<bool> { Ok(is(n, "ch")) };
    let unprefixed: Vec<NodeRef<'_>> = elements(&doc, "t").into_iter().filter(|n| n.name().unwrap().namespace.is_none()).collect();
    let got: Vec<Vec<Marker>> = unprefixed
        .iter()
        .map(|t| {
            let count = |n: NodeRef<'_>| -> weft_xdm::XdmResult<bool> { Ok(rt::same_kind_and_name(n, *t)) };
            rt::number_any(*t, &count, Some(&from)).unwrap()
        })
        .collect();
    assert_eq!(got, ns(&[&[1], &[2], &[3], &[1], &[2]]));
}

#[test]
fn multiple_and_its_format() {
    // c: level="multiple" count="ch|s|t" format="1.a" → 1.a,1.b.a,1.b.b,2.a,2.b.a
    let doc = Document::parse(DOC).unwrap();
    let is = |n: NodeRef<'_>| {
        n.kind() == NodeKind::Element
            && n.name().unwrap().namespace.is_none()
            && ["ch", "s", "t"].contains(&n.name().unwrap().local.as_ref())
    };
    let count = |n: NodeRef<'_>| -> weft_xdm::XdmResult<bool> { Ok(is(n)) };
    let unprefixed: Vec<NodeRef<'_>> = elements(&doc, "t").into_iter().filter(|n| n.name().unwrap().namespace.is_none()).collect();
    let formatted: Vec<String> = unprefixed
        .iter()
        .map(|t| rt::format_numbers(&rt::number_multiple(*t, &count, None).unwrap(), "", &[("1", Some(".")), ("a", None)], "", &NumberOptions::default()))
        .collect();
    assert_eq!(formatted, ["1.a", "1.b.a", "1.b.b", "2.a", "2.b.a"]);
}

#[test]
fn format_tokens() {
    let one = |n: u64, tok: &str| rt::format_numbers(&[Marker::N(n)], "", &[(tok, None)], "", &NumberOptions::default());
    assert_eq!(one(7, "i"), "vii");
    assert_eq!(one(28, "A"), "AB");
    assert_eq!(one(5, "01"), "05");
    assert_eq!(one(27, "a"), "aa");
    assert_eq!(one(0, "1"), "0");
    // j: value (1,2) format "1-a" → 1-b; "[1]" → [3].
    assert_eq!(rt::format_numbers(&[Marker::N(1), Marker::N(2)], "", &[("1", Some("-")), ("a", None)], "", &NumberOptions::default()), "1-b");
    assert_eq!(rt::format_numbers(&[Marker::N(3)], "[", &[("1", None)], "]", &NumberOptions::default()), "[3]");
    assert_eq!(rt::format_numbers(&[Marker::NaN], "", &[("1", None)], "", &NumberOptions::default()), "NaN");
}

// ---- §12.1 / §12.4 options — SaxonJ-HE 13.0's answers (probes nx / ny) ----

fn fmt(markers: &[Marker], tok: &str, opts: &NumberOptions) -> String {
    rt::format_numbers(markers, "", &[(tok, None)], "", opts)
}

#[test]
fn words_follow_the_engine_and_saxon() {
    let o = NumberOptions::default();
    let one = |n: u64, tok: &str| fmt(&[Marker::N(n)], tok, &o);
    assert_eq!(one(1001, "w"), "one thousand and one");
    assert_eq!(one(1100, "w"), "one thousand one hundred");
    assert_eq!(one(1234567890, "w"), "one billion two hundred and thirty-four million five hundred and sixty-seven thousand eight hundred and ninety");
    assert_eq!(one(101, "Ww"), "One Hundred and One");
    assert_eq!(one(1234, "W"), "ONE THOUSAND TWO HUNDRED AND THIRTY-FOUR");
    let ord = NumberOptions { ordinal: true, ..Default::default() };
    let ordn = |n: u64, tok: &str| fmt(&[Marker::N(n)], tok, &ord);
    assert_eq!(ordn(1000000, "w"), "one millionth");
    assert_eq!(ordn(1002, "w"), "one thousand and second");
    assert_eq!(ordn(21, "Ww"), "Twenty-First");
    assert_eq!(ordn(20, "w"), "twentieth");
}

#[test]
fn grouping_and_ordinal_suffixes() {
    let g = |sep: &str, size: usize| NumberOptions { grouping: Some((sep.to_string(), size)), ..Default::default() };
    assert_eq!(fmt(&[Marker::N(1234567)], "1", &g(",", 3)), "1,234,567");
    assert_eq!(fmt(&[Marker::N(5)], "0001", &g(",", 2)), "00,05");
    assert_eq!(fmt(&[Marker::N(1234)], "i", &g(",", 2)), "mccxxxiv");
    let o = NumberOptions { ordinal: true, grouping: Some((",".to_string(), 3)), ..Default::default() };
    assert_eq!(fmt(&[Marker::N(12345)], "1", &o), "12,345th");
    let ord = NumberOptions { ordinal: true, ..Default::default() };
    assert_eq!(fmt(&[Marker::N(3)], "01", &ord), "03rd");
    assert_eq!(fmt(&[Marker::N(3)], "a", &ord), "c");
    assert_eq!(fmt(&[Marker::N(113)], "1", &ord), "113th");
}

#[test]
fn options_are_checked_and_start_at_rebases() {
    let opts = |sep, size, ord, lang, lv, start| rt::number_options(sep, size, ord, lang, lv, start);
    assert!(opts(Some(","), Some("3"), None, None, None, None).unwrap().grouping.is_some());
    assert!(opts(Some(","), None, None, None, None, None).unwrap().grouping.is_none());
    assert!(opts(Some(","), Some("0"), None, None, None, None).unwrap().grouping.is_none());
    assert_eq!(opts(None, Some("x"), None, None, None, None).unwrap_err().code, "XTDE0030");
    assert_eq!(opts(None, None, None, Some("#"), None, None).unwrap_err().code, "XTDE0030");
    assert_eq!(opts(None, None, None, None, Some("bogus"), None).unwrap_err().code, "XTDE0030");
    assert_eq!(opts(None, None, None, None, None, Some("  2 ")).unwrap_err().code, "XTDE0030");
    assert!(opts(None, None, None, Some("en-GB"), Some("traditional"), None).is_ok());
    // ordinal: cardinal for "", no, 0, false (the spec; Saxon HE reads "no" as ordinal).
    for v in ["", "no", "0", "false"] {
        assert!(!opts(None, None, Some(v), None, None, None).unwrap().ordinal);
    }
    for v in ["yes", "1", "true", "-e", "%spellout-ordinal"] {
        assert!(opts(None, None, Some(v), None, None, None).unwrap().ordinal);
    }
    let o = opts(None, None, None, None, None, Some("3 0 0")).unwrap();
    let rebased = rt::number_rebase(vec![Marker::N(1); 4], &o.start_at);
    assert_eq!(rt::format_numbers(&rebased, "", &[("1", Some("."))], ".", &o), "3.0.0.0.");
    let neg = rt::number_rebase(vec![Marker::N(1)], &[-2]);
    assert_eq!(fmt(&neg, "i", &NumberOptions::default()), "-2");
}

#[test]
fn a_key_whose_use_expression_calls_back_is_xtde0640() {
    // XSLT30TS error-0640g: k1's use expression is key('k2', …) and k2's
    // is key('k1', …). The engine raises XTDE0640; this kernel used to
    // recurse until the stack aborted, which is not an error a caller can
    // catch or the ratchet can tell from agreement.
    let doc = Document::parse(r#"<r><a code="2" value="7"/></r>"#).unwrap();
    let matches = |n: NodeRef<'_>| -> weft_xdm::XdmResult<bool> {
        Ok(n.kind() == NodeKind::Element && n.name().unwrap().local.as_ref() == "a")
    };
    // k1's use = key('k1', 'x') — the shortest circle there is, and the
    // one a depth guard would only notice much later.
    fn use_k1<'d>(f: &Focus<'d>) -> weft_xdm::XdmResult<rt::Seq<'d>> {
        let defs = [rt::KeyDef { matches: &|n: NodeRef<'_>| Ok(n.kind() == NodeKind::Element), use_expr: &|_: &Focus<'_>| Ok(vec![]) }];
        rt::key_lookup("Q{}k1", f, &defs, &[s("x")], None)
    }
    let defs = [rt::KeyDef { matches: &matches, use_expr: &use_k1 }];
    let focus = Focus::of_node(doc.root_ref());
    let r = rt::key_lookup("Q{}k1", &focus, &defs, &[s("2")], None);
    assert_eq!(r.unwrap_err().code, "XTDE0640");
}

#[test]
fn a_key_that_calls_a_different_key_is_not_circular() {
    // The control: k1's use calls k2, and k2's use calls neither. The
    // guard must let this through — a key calling a key is ordinary.
    let doc = Document::parse(r#"<r><a code="2">p</a></r>"#).unwrap();
    let elem = |n: NodeRef<'_>| -> weft_xdm::XdmResult<bool> { Ok(n.kind() == NodeKind::Element) };
    fn use_k2<'d>(f: &Focus<'d>) -> weft_xdm::XdmResult<rt::Seq<'d>> {
        let inner = [rt::KeyDef { matches: &|n: NodeRef<'_>| Ok(n.kind() == NodeKind::Element), use_expr: &|_: &Focus<'_>| Ok(vec![]) }];
        rt::key_lookup("Q{}k2", f, &inner, &[s("nothing")], None)?;
        Ok(vec![s("2")])
    }
    let defs = [rt::KeyDef { matches: &elem, use_expr: &use_k2 }];
    let focus = Focus::of_node(doc.root_ref());
    let found = rt::key_lookup("Q{}k1", &focus, &defs, &[s("2")], None).unwrap();
    assert_eq!(found.len(), 2, "r and a both have the key value");
}

#[test]
fn the_in_flight_mark_is_dropped_when_the_key_raises() {
    // A key whose use expression RAISES leaves no mark behind: the next
    // lookup of the same key must not read as circular. (The guard pops
    // on the error path because it is a Drop, not a statement.)
    let doc = Document::parse(r#"<r><a code="2"/></r>"#).unwrap();
    let elem = |n: NodeRef<'_>| -> weft_xdm::XdmResult<bool> { Ok(n.kind() == NodeKind::Element) };
    let boom = |_: &Focus<'_>| -> weft_xdm::XdmResult<rt::Seq<'_>> {
        Err(weft_xdm::error::XdmError::new("FORG0001", "boom"))
    };
    let raising = [rt::KeyDef { matches: &elem, use_expr: &boom }];
    let focus = Focus::of_node(doc.root_ref());
    assert_eq!(rt::key_lookup("Q{}k1", &focus, &raising, &[s("2")], None).unwrap_err().code, "FORG0001");
    let quiet = [rt::KeyDef { matches: &elem, use_expr: &|_: &Focus<'_>| Ok(vec![s("2")]) }];
    let found = rt::key_lookup("Q{}k1", &focus, &quiet, &[s("2")], None).unwrap();
    assert_eq!(found.len(), 2, "the second lookup is not read as circular");
}
