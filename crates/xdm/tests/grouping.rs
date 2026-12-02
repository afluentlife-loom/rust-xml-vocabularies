//! `xsl:for-each-group` (XSLT 3.0 §14) and `fn:local-name`. Every
//! expectation is the engine's answer and SaxonJ-HE 13.0's (probes grp/
//! and ln/, 2026-09-19).

use weft_xdm::rt::{self, Item};
use weft_xdm::value::AtomicValue;
use weft_xdm::{Document, NodeKind};

fn s(v: &str) -> Item<'static> {
    Item::Atomic(AtomicValue::String(v.into(), weft_xdm::value::StrType::Str))
}
fn i(v: i64) -> Item<'static> {
    Item::Atomic(AtomicValue::Integer(v.into()))
}
fn d(v: f64) -> Item<'static> {
    Item::Atomic(AtomicValue::Double(v))
}
fn sizes(groups: &[rt::Group<'_>]) -> Vec<usize> {
    groups.iter().map(|g| g.items.len()).collect()
}

#[test]
fn group_by_keys_by_deep_equal_in_first_appearance_order() {
    // (1, 2.0, NaN, '1', untyped '1', NaN, 1e0) group-by "." → [2][1][2][2]
    let pop = vec![
        i(1),
        Item::Atomic(AtomicValue::Double(2.0)),
        d(f64::NAN),
        s("1"),
        Item::Atomic(AtomicValue::UntypedAtomic("1".into())),
        d(f64::NAN),
        d(1.0),
    ];
    let groups = rt::group_by(pop, |f: &rt::Focus<'static>| Ok(vec![f.item.clone().unwrap()]), false).unwrap();
    assert_eq!(sizes(&groups), [2, 1, 2, 2]);
}

#[test]
fn group_by_a_sequence_key_joins_each_distinct_value_unless_composite() {
    // keys ("a"), ("b"), ("a"), (), ("b","c") → a:{1,3} b:{2,5} c:{5}; composite: one key each
    let keys: Vec<Vec<&str>> = vec![vec!["a"], vec!["b"], vec!["a"], vec![], vec!["b", "c"]];
    let pop: Vec<Item<'static>> = (1..=5).map(i).collect();
    let k = keys.clone();
    let key = move |f: &rt::Focus<'static>| Ok(k[f.position - 1].iter().map(|v| s(v)).collect());
    let groups = rt::group_by(pop.clone(), key, false).unwrap();
    assert_eq!(sizes(&groups), [2, 2, 1]);
    let k = keys.clone();
    let key = move |f: &rt::Focus<'static>| Ok(k[f.position - 1].iter().map(|v| s(v)).collect());
    let groups = rt::group_by(pop, key, true).unwrap();
    assert_eq!(sizes(&groups), [2, 1, 1, 1], "composite: (a) twice, (b), (), (b c)");
    assert_eq!(groups[2].key.len(), 0, "an empty composite key is a key");
}

#[test]
fn group_adjacent_needs_exactly_one_key_value_unless_composite() {
    let pop: Vec<Item<'static>> = (1..=3).map(i).collect();
    let err = rt::group_adjacent(pop.clone(), |f: &rt::Focus<'static>| Ok(if f.position == 2 { vec![] } else { vec![s("x")] }), false);
    assert_eq!(err.err().map(|e| e.code).as_deref(), Some("XTTE1100"));
    let groups = rt::group_adjacent(pop, |f: &rt::Focus<'static>| Ok(vec![s(if f.position == 3 { "y" } else { "x" })]), false).unwrap();
    assert_eq!(sizes(&groups), [2, 1]);
}

#[test]
fn starting_and_ending_with_split_the_population() {
    // i i i i i h i h i: starting-with h → [5][2][2]; ending-with h → [6][2][1]
    let names = ["i", "i", "i", "i", "i", "h", "i", "h", "i"];
    let pop: Vec<Item<'static>> = names.iter().map(|n| s(n)).collect();
    let is_h = |it: &Item<'static>| Ok(it.string_value().unwrap() == "h");
    assert_eq!(sizes(&rt::group_starting_with(pop.clone(), is_h).unwrap()), [5, 2, 2]);
    assert_eq!(sizes(&rt::group_ending_with(pop, is_h).unwrap()), [6, 2, 1]);
}

#[test]
fn local_name_of_each_node_kind() {
    let doc = Document::parse("<p:r xmlns:p=\"urn:p\" p:a=\"1\"><?tgt d?>t</p:r>").unwrap();
    let r = doc.root_ref().children().next().unwrap();
    let one = |n| rt::fn_local_name(&[Item::Node(n)]).unwrap()[0].string_value().unwrap();
    assert_eq!(one(r), "r");
    assert_eq!(one(r.attributes().next().unwrap()), "a");
    let pi = r.children().find(|c| c.kind() == NodeKind::ProcessingInstruction).unwrap();
    assert_eq!(one(pi), "tgt");
    assert_eq!(one(doc.root_ref()), "");
    assert_eq!(rt::fn_local_name(&[]).unwrap()[0].string_value().unwrap(), "");
    assert_eq!(rt::fn_local_name(&[i(1)]).err().map(|e| e.code).as_deref(), Some("XPTY0004"));
}
