//! cl plan-0666 (decision 1132; cl plan-0637 W16): the document's namespace
//! table — every element's namespace nodes (XPath 3.1 §3.3.2.1, XDM 3.1
//! §6.2) — is built in one pass, each element's in-scope bindings from its
//! parent's, shared until the element declares, so a document N deep costs N
//! steps. At cl plan-0666's base each element walked its ancestors twice:
//! 100,000 nested elements took 91 s natively and 1,000,000 did not answer
//! within 300 s in any tier; after, 1,000,000 answers in about a second in
//! each. Each cell is held to a time a quadratic table cannot meet.

use weft_xdm::host;
use weft_xdm::{Document, NodeKind, NodeRef};

/// N nested elements `a': `xmlns:p' on the first, `xmlns:q' at N/2, the
/// default declared at 3N/5 and undeclared at 7N/10.
fn nested(n: usize) -> String {
    let mut s = String::with_capacity(n * 4 + 64);
    for i in 0..n {
        s.push_str(match i {
            0 => "<a xmlns:p='urn:p'>",
            _ if i == n / 2 => "<a xmlns:q='urn:q'>",
            _ if i == 3 * n / 5 => "<a xmlns='urn:d'>",
            _ if i == 7 * n / 10 => "<a xmlns=''>",
            _ => "<a>",
        });
    }
    for _ in 0..n {
        s.push_str("</a>");
    }
    s
}

/// The element K levels down (from 0), by the child axis.
fn at_depth<'d>(doc: &'d Document, k: usize) -> NodeRef<'d> {
    let mut e = doc.root_ref().children().find(|c| c.kind() == NodeKind::Element).expect("the outermost a");
    for _ in 0..k {
        e = e.children().find(|c| c.kind() == NodeKind::Element).expect("a child a");
    }
    e
}

/// Element E's namespace nodes as `prefix=uri' (`=uri' the default).
fn bindings(e: NodeRef<'_>) -> Vec<String> {
    e.namespaces().iter().map(|n| format!("{}={}", n.name().map(|q| q.local.to_string()).unwrap_or_default(), n.value().unwrap_or(""))).collect()
}

fn hold(n: usize, seconds: u64) {
    let doc = Document::parse(&nested(n)).expect("well-formed");
    // the kernel host's clock: a page has no std::time::Instant
    let t = host::elapsed();
    // the deepest element: the default undeclared again; q nearer than p
    assert_eq!(bindings(at_depth(&doc, n - 1)), ["xml=http://www.w3.org/XML/1998/namespace", "q=urn:q", "p=urn:p"]);
    // between the default's declaration and its undeclaration
    assert_eq!(bindings(at_depth(&doc, 13 * n / 20)), ["xml=http://www.w3.org/XML/1998/namespace", "=urn:d", "q=urn:q", "p=urn:p"]);
    // above the middle: p alone
    assert_eq!(bindings(at_depth(&doc, n / 4)), ["xml=http://www.w3.org/XML/1998/namespace", "p=urn:p"]);
    let took = host::elapsed().since(t);
    println!("NS-TABLE-0666 n={n} {:.3} s", took.as_secs_f64());
    assert!(took.as_secs() < seconds, "{n} nested elements' namespace table took {took:?} (at most {seconds} s; quadratic in depth?)");
}

#[test]
fn a_namespace_table_100_000_deep_is_linear() {
    hold(100_000, 10);
}

#[test]
fn a_namespace_table_1_000_000_deep_answers() {
    hold(1_000_000, 60);
}
