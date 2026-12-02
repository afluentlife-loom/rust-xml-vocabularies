//! Path patterns (XSLT 3.0 §5.5.3) walked by `rt::matches_path` as the
//! engine walks them (patterns.lisp MATCH-PATTERN-ON-NODE). The W3C suite
//! cases the Rust tier compiles today exercise three multi-step patterns,
//! twenty-four absolute ones and NO `//` connector, so the connector walk
//! and its backtracking are held here, each case against the engine's own
//! answer for the same pattern and document.

use weft_xdm::rt::{self, NameTest, PatternStep};
use weft_xdm::{Document, NodeRef};

const DOC: &str = "<r><a><b><c/></b></a><b><c/></b><x><a><b><b><c/></b></b></a></x><a/></r>";

/// Every element named NAME, in document order.
fn named<'d>(doc: &'d Document, name: &str) -> Vec<NodeRef<'d>> {
    doc.root_ref()
        .descendants()
        .into_iter()
        .filter(|n| n.name().map(|q| &*q.local == name).unwrap_or(false))
        .collect()
}

/// Which elements named LAST match the pattern of NAMES (outermost first,
/// "//" for a connector); ABSOLUTE for a leading `/`.
fn matches(doc: &Document, names: &[&'static str], absolute: bool) -> Vec<bool> {
    let tests: Vec<Box<dyn Fn(NodeRef<'_>) -> weft_xdm::XdmResult<bool>>> = names
        .iter()
        .enumerate()
        .map(|(k, n)| {
            let innermost = k == names.len() - 1;
            let n: &'static str = n;
            Box::new(move |node: NodeRef<'_>| {
                Ok(if innermost {
                    rt::matches_child_element(node, NameTest::Local(n))
                } else {
                    rt::matches_element(node, NameTest::Local(n))
                })
            }) as Box<dyn Fn(NodeRef<'_>) -> weft_xdm::XdmResult<bool>>
        })
        .collect();
    let steps: Vec<PatternStep<'_, '_>> = names
        .iter()
        .zip(tests.iter())
        .map(|(n, t)| if *n == "//" { PatternStep::Connector } else { PatternStep::Step(t.as_ref()) })
        .collect();
    let last = names.last().unwrap();
    named(doc, last).into_iter().map(|n| rt::matches_path(n, &steps, absolute).unwrap()).collect()
}

fn doc() -> std::rc::Rc<Document> {
    Document::parse(DOC).unwrap()
}

#[test]
fn child_steps_test_the_parent() {
    // b elements: a/b, r/b, a/b (in x), b/b (in x) — `a/b` matches the 1st and 3rd.
    assert_eq!(matches(&doc(), &["a", "b"], false), vec![true, false, true, false]);
}

#[test]
fn a_connector_reaches_any_ancestor() {
    // c elements: a/b/c, r/b/c, x/a/b/b/c — `a//c` matches the 1st and 3rd.
    assert_eq!(matches(&doc(), &["a", "//", "c"], false), vec![true, false, true]);
}

#[test]
fn a_connector_backtracks_past_the_nearer_choice() {
    // `a/b//c` on x/a/b/b/c: the NEAREST b's parent is a b, not an a; only the
    // farther b qualifies — greedy nearest-ancestor would answer false.
    assert_eq!(matches(&doc(), &["a", "b", "//", "c"], false), vec![true, false, true]);
}

#[test]
fn an_absolute_pattern_starts_at_a_child_of_the_document() {
    // `/r` matches the root element; `/a` matches no a (none is the root's child).
    assert_eq!(matches(&doc(), &["r"], true), vec![true]);
    assert_eq!(matches(&doc(), &["a"], true), vec![false, false, false]);
    // `//a` is absolute too, and matches every a in the document.
    assert_eq!(matches(&doc(), &["//", "a"], true), vec![true, true, true]);
    // `/r/b` matches only the b directly under r.
    assert_eq!(matches(&doc(), &["r", "b"], true), vec![false, true, false, false]);
}

#[test]
fn a_name_test_matches_only_the_principal_node_kind() {
    // number-4701: `from="/*"` must not match a top-level processing
    // instruction, which has a name (its target) but is not an element.
    let doc = weft_xdm::Document::parse("<?thing?><top/>").unwrap();
    let kids: Vec<_> = doc.root_ref().children().collect();
    let pi = kids.iter().find(|n| n.kind() == weft_xdm::NodeKind::ProcessingInstruction).expect("the PI");
    let top = kids.iter().find(|n| n.kind() == weft_xdm::NodeKind::Element).expect("the element");
    let any = weft_xdm::rt::StepTest::Name(weft_xdm::rt::NameTest::Any);
    assert!(!weft_xdm::rt::matches_step(*pi, weft_xdm::rt::StepAxis::Child, any));
    assert!(weft_xdm::rt::matches_step(*top, weft_xdm::rt::StepAxis::Child, any));
}

#[test]
fn a_child_step_matches_a_parentless_element_comment_pi_or_text_node() {
    // XSLT 3.0 §5.5.3, CHILD-OR-TOP: `match="text()"` fires for the text
    // node an `as="text()"` variable holds (match-106, 112–118). Such
    // nodes are parentless; an attribute is not placed on the child axis.
    use weft_xdm::builder::Builder;
    use weft_xdm::rt::{Item, KindTest, StepAxis, StepTest};
    let arena = weft_xdm::arena::TreeArena::new();
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    b.text("t").comment("c").start_element(weft_xdm::tree::QName::new(None, None, "e")).end_element();
    let items = b.finish_items(&arena, None).unwrap();
    let node = |i: usize| items[i].as_node().unwrap();
    assert!(node(0).parent().is_none());
    assert!(rt::matches_step(node(0), StepAxis::Child, StepTest::Kind(KindTest::Text)));
    assert!(rt::matches_step(node(1), StepAxis::Child, StepTest::Kind(KindTest::Comment)));
    assert!(rt::matches_step(node(2), StepAxis::Child, StepTest::Name(NameTest::Any)));
    let _ = Item::Node(node(0));
}
