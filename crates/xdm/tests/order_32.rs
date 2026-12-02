//! Document order past 4,096 nodes (cl plan-0219, decision 335a). A node's
//! order key is its index shifted left by NS_SHIFT (20) to leave room for
//! the namespace nodes between an element and its attributes; in a usize
//! that shift loses the index's high bits on a 32-bit target (wasm32-wasip1)
//! from the 4,096th node, so a later node keyed below an earlier one and a
//! sorted sequence came out of document order. The key is a u64 on every
//! target. Natively this holds trivially; run it on wasm32 to see the rule.

use weft_xdm::Document;

#[test]
fn order_keys_rise_in_document_order_past_4096_nodes() {
    let mut xml = String::from("<r>");
    for _ in 0..5000 {
        xml.push_str("<e/>");
    }
    xml.push_str("<last xmlns:p=\"urn:p\" a=\"1\"><c/></last></r>");
    let doc = Document::parse(&xml).unwrap();
    let all = doc.root_ref().descendants();
    assert!(all.len() > 5000);
    let keys: Vec<_> = all.iter().map(|n| n.order_key()).collect();
    assert!(keys.windows(2).all(|w| w[0] < w[1]), "an order key fell in document order");

    // a namespace node sits after its element, before its attributes and children
    let last = *all.iter().find(|n| n.name().is_some_and(|q| &*q.local == "last")).unwrap();
    let ns = last.namespaces();
    assert!(!ns.is_empty());
    let attr = last.attributes().next().unwrap();
    let child = last.children().next().unwrap();
    for n in &ns {
        assert!(last.order_key() < n.order_key() && n.order_key() < attr.order_key() && n.order_key() < child.order_key());
    }
}
