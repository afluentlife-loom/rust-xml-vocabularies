//! Document order across documents (XDM 3.1 §2.4: stable and
//! implementation-dependent between documents). A compiled stylesheet's
//! sequence can mix the source with a temporary tree; the engine puts the
//! source first (`/r/a[1] | $v/x` answers `a x`), and sorting by the node's
//! index alone interleaved the two documents. No W3C suite case mixes them
//! in one sorted sequence — the ratchet's falsification (order by index)
//! stayed green — so the rule is held here.

use weft_xdm::arena::TreeArena;
use weft_xdm::builder::Builder;
use weft_xdm::rt::{self, Item};
use weft_xdm::tree::QName;
use weft_xdm::Document;

#[test]
fn the_source_precedes_a_tree_built_after_it() {
    // The source has several nodes, so its <a> sits at a HIGHER index than
    // the tree's <x>: an index-only sort would put <x> first.
    let source = Document::parse("<r><pad/><pad/><a/></r>").unwrap();
    let a = source.root_ref().descendants().into_iter().find(|n| n.name().map(|q| &*q.local == "a").unwrap_or(false)).unwrap();

    let arena = TreeArena::new();
    let mut b = Builder::new();
    b.start_element(QName::new(None, None, "x"));
    b.end_element();
    let x = arena.alloc(b.finish()).root_ref().children().next().unwrap();
    assert!(x.document_order() < a.document_order(), "the test needs the tree's index to be lower");

    // A path step's result is sorted into document order.
    let mixed = rt::path_expr_step(vec![Item::Node(x), Item::Node(a)], |f| f.context()).unwrap();
    let names: Vec<String> = mixed
        .iter()
        .map(|i| i.as_node().unwrap().name().unwrap().local.to_string())
        .collect();
    assert_eq!(names, vec!["a", "x"]);
}
