//! plan-0213 S2 (H2): the host's XPath, end to end — typed results, the
//! engine's error codes, documents and node handles, variables, host
//! functions, and one compiled handle evaluated from many threads.

use std::sync::Arc;
use xpath_ffi::{Document, HostFunction, Item, ItemSequence, NodeKind, StaticContext, Variable, XPath, XPathError};

const _: () = {
    const fn send_sync<T: Send + Sync>() {}
    send_sync::<XPath>();
    send_sync::<Document>();
    send_sync::<xpath_ffi::Node>();
    send_sync::<StaticContext>();
    send_sync::<Item>();
};

fn eval(text: &str) -> Result<Vec<Item>, XPathError> {
    XPath::compile(text.into(), StaticContext::new())?.evaluate(None, Vec::new())
}

fn code(text: &str) -> String {
    match eval(text) {
        Err(e) => e.code().to_string(),
        Ok(v) => panic!("{text}: {v:?}"),
    }
}

#[test]
fn typed_results() {
    let v = eval("(1, 'a', 2.5, 1e0, true(), xs:float(1.5), xs:untypedAtomic('u'), xs:anyURI('http://x'), xs:QName('fn:abs'), xs:date('2026-11-13'), xs:byte(7), 100000000000000000000)").unwrap();
    let shown: Vec<String> = v.iter().map(|i| format!("{i:?}")).collect();
    assert_eq!(
        shown,
        vec![
            r#"Integer { value: 1, type_name: "xs:integer" }"#,
            r#"String { value: "a", type_name: "xs:string" }"#,
            r#"Decimal { lexical: "2.5" }"#,
            "Double { value: 1.0 }",
            "Boolean { value: true }",
            "Float { value: 1.5 }",
            r#"UntypedAtomic { value: "u" }"#,
            r#"AnyUri { value: "http://x" }"#,
            r#"QName { name: QName { namespace: Some("http://www.w3.org/2005/xpath-functions"), prefix: Some("fn"), local: "abs" } }"#,
            r#"Atomic { type_name: "xs:date", lexical: "2026-11-13" }"#,
            r#"Integer { value: 7, type_name: "xs:byte" }"#,
            r#"Atomic { type_name: "xs:integer", lexical: "100000000000000000000" }"#,
        ]
    );
    match eval("map{'a': 1, 'b': (2, 3)}, [1, (2, 3)], abs#1, function($x) {$x}").unwrap().as_slice() {
        [Item::Map { entries }, Item::Array { members }, Item::Function { name: Some(n), arity: 1 }, Item::Function { name: None, arity: 1 }] => {
            assert_eq!(entries.len(), 2);
            assert_eq!(members.len(), 2);
            assert_eq!(members[1].items.len(), 2);
            assert_eq!(n.local, "abs");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_engines_error_codes() {
    assert_eq!(code("1 +"), "XPST0003");
    assert_eq!(code("1 = 2 = 3"), "XPST0003");
    assert_eq!(code("p:f()"), "XPST0081");
    assert_eq!(code("$x"), "XPST0008");
    assert_eq!(code("nosuch()"), "XPST0017");
    assert_eq!(code("1 cast as xs:nosuch"), "XPST0051");
    assert_eq!(code("1 idiv 0"), "FOAR0001");
    assert_eq!(code("'a' + 1"), "XPTY0004");
    assert_eq!(code("xs:integer('x')"), "FORG0001");
    assert_eq!(code("error(xs:QName('err:FOER0000'), 'raised')"), "FOER0000");
    assert_eq!(code("."), "XPDY0002");
    // 4.0 syntax under 3.1, as the engine refuses it
    assert_eq!(code("1 otherwise 2"), "XPST0003");
    assert_eq!(code("{ 'a': 1 }"), "XPST0003");
    assert!(matches!(eval("1 +"), Err(XPathError::Static { .. })));
    assert!(matches!(eval("1 idiv 0"), Err(XPathError::Dynamic { .. })));
}

const XML: &str = r#"<doc xmlns:p="urn:p"><a id="1">one</a><a id="2">two</a><p:b>three</p:b></doc>"#;

#[test]
fn documents_and_node_handles() {
    let doc = Document::parse(XML.into()).unwrap();
    let ctx = StaticContext::new();
    ctx.add_namespace("q".into(), "urn:p".into());
    let x = XPath::compile("//a, //q:b, //a/@id, count(//*)".into(), ctx).unwrap();
    let v = x.evaluate_document(Arc::clone(&doc), Vec::new()).unwrap();
    assert_eq!(v.len(), 6);
    let nodes: Vec<&Arc<xpath_ffi::Node>> = v.iter().filter_map(|i| if let Item::Node { node } = i { Some(node) } else { None }).collect();
    assert_eq!(nodes.len(), 5);
    assert_eq!(nodes[0].kind(), NodeKind::Element);
    assert_eq!(nodes[0].string_value(), "one");
    assert_eq!(nodes[2].name().unwrap().namespace.as_deref(), Some("urn:p"));
    assert_eq!(nodes[3].kind(), NodeKind::Attribute);
    assert_eq!(nodes[3].string_value(), "1");
    assert!(matches!(v[5], Item::Integer { value: 4, .. }));
    assert!(Arc::ptr_eq(&nodes[0].document().unwrap(), &doc));
    // a node handle as the context of a later evaluation, and as a variable
    let y = XPath::compile("following-sibling::*[1]/string()".into(), StaticContext::new()).unwrap();
    assert!(matches!(y.evaluate(Some(Item::Node { node: Arc::clone(nodes[0]) }), Vec::new()).unwrap().as_slice(), [Item::String { value, .. }] if value == "two"));
    let ctx = StaticContext::new();
    ctx.declare_variable("n".into()).unwrap();
    let z = XPath::compile("$n is (/doc/a)[1], $n/..".into(), ctx).unwrap();
    let w = z.evaluate_document(Arc::clone(&doc), vec![Variable { name: "n".into(), value: vec![Item::Node { node: Arc::clone(nodes[0]) }] }]).unwrap();
    assert!(matches!(w[0], Item::Boolean { value: true }));
    match &w[1] {
        Item::Node { node } => assert_eq!(node.name().unwrap().local, "doc"),
        other => panic!("{other:?}"),
    }
    // the same node from two evaluations is the same node
    let again = x.evaluate_document(Arc::clone(&doc), Vec::new()).unwrap();
    match (&v[0], &again[0]) {
        (Item::Node { node: a }, Item::Node { node: b }) => assert!(a.is_same(Arc::clone(b))),
        other => panic!("{other:?}"),
    }
    // fn:serialize keeps the element's in-scope namespaces
    assert_eq!(nodes[0].xml().unwrap(), r#"<a xmlns:p="urn:p" id="1">one</a>"#);
    // bytes, with a byte order mark
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(XML.as_bytes());
    let d2 = Document::parse_bytes(bytes).unwrap();
    assert!(matches!(XPath::compile("count(//a)".into(), StaticContext::new()).unwrap().evaluate_document(d2, Vec::new()).unwrap().as_slice(), [Item::Integer { value: 2, .. }]));
    assert!(Document::parse("<a>".into()).is_err());
}

#[test]
fn a_tree_an_evaluation_built_outlives_it() {
    let x = XPath::compile("analyze-string('a1b22', '\\d+')/*".into(), StaticContext::new()).unwrap();
    let v = x.evaluate(None, Vec::new()).unwrap();
    let names: Vec<String> = v.iter().map(|i| if let Item::Node { node } = i { node.name().unwrap().local } else { panic!() }).collect();
    assert_eq!(names, ["non-match", "match", "non-match", "match"]);
    if let Item::Node { node } = &v[1] {
        assert!(node.document().is_none());
        assert_eq!(node.string_value(), "1");
        assert!(node.xml().unwrap().contains(">1</"));
        // the tree as the input of another evaluation
        let y = XPath::compile("string(..)".into(), StaticContext::new()).unwrap();
        assert!(matches!(y.evaluate(Some(Item::Node { node: Arc::clone(node) }), Vec::new()).unwrap().as_slice(), [Item::String { value, .. }] if value == "a1b22"));
    }
}

#[test]
fn variables() {
    let ctx = StaticContext::new();
    ctx.add_namespace("p".into(), "urn:p".into());
    ctx.declare_variable("x".into()).unwrap();
    ctx.declare_variable("p:y".into()).unwrap();
    ctx.declare_variable("Q{urn:z}z".into()).unwrap();
    let x = XPath::compile("$x + $p:y, $Q{urn:z}z instance of xs:date, $p:y treat as xs:integer".into(), ctx).unwrap();
    let vars = vec![
        Variable { name: "x".into(), value: vec![Item::Integer { value: 40, type_name: String::new() }] },
        Variable { name: "Q{urn:p}y".into(), value: vec![Item::Integer { value: 2, type_name: "xs:integer".into() }] },
        Variable { name: "Q{urn:z}z".into(), value: vec![Item::Atomic { type_name: "xs:date".into(), lexical: "2026-11-13".into() }] },
    ];
    let v = x.evaluate(None, vars.clone()).unwrap();
    assert!(matches!(v.as_slice(), [Item::Integer { value: 42, .. }, Item::Boolean { value: true }, Item::Integer { value: 2, .. }]), "{v:?}");
    // a declared variable left unbound
    assert_eq!(x.evaluate(None, vars[..1].to_vec()).unwrap_err().code(), "XPDY0002");
    // a value that is not the type's
    let bad = vec![vars[0].clone(), vars[1].clone(), Variable { name: "Q{urn:z}z".into(), value: vec![Item::Atomic { type_name: "xs:date".into(), lexical: "nope".into() }] }];
    assert_eq!(x.evaluate(None, bad).unwrap_err().code(), "FORG0001");
    // maps and arrays in
    let ctx = StaticContext::new();
    ctx.declare_variable("m".into()).unwrap();
    let m = XPath::compile("$m?a + array:size($m?b)".into(), ctx).unwrap();
    let map = Item::Map {
        entries: vec![
            xpath_ffi::MapEntry { key: Item::String { value: "a".into(), type_name: String::new() }, value: vec![Item::Integer { value: 1, type_name: String::new() }] },
            xpath_ffi::MapEntry {
                key: Item::String { value: "b".into(), type_name: String::new() },
                value: vec![Item::Array { members: vec![ItemSequence { items: vec![] }, ItemSequence { items: vec![] }] }],
            },
        ],
    };
    assert!(matches!(m.evaluate(None, vec![Variable { name: "m".into(), value: vec![map] }]).unwrap().as_slice(), [Item::Integer { value: 3, .. }]));
}

struct Twice;
impl HostFunction for Twice {
    fn call(&self, arguments: Vec<ItemSequence>) -> Result<Vec<Item>, XPathError> {
        Ok(arguments[0].items.iter().flat_map(|i| [i.clone(), i.clone()]).collect())
    }
}

struct Fail;
impl HostFunction for Fail {
    fn call(&self, _: Vec<ItemSequence>) -> Result<Vec<Item>, XPathError> {
        Err(XPathError::Dynamic { code: "HOST0001".into(), message: "the host says no".into() })
    }
}

/// A node's name, read through the handle while the evaluation runs.
struct NameOf;
impl HostFunction for NameOf {
    fn call(&self, arguments: Vec<ItemSequence>) -> Result<Vec<Item>, XPathError> {
        match arguments[0].items.as_slice() {
            [Item::Node { node }] => Ok(vec![Item::String { value: node.name().map(|q| q.local).unwrap_or_default(), type_name: String::new() }, Item::Node { node: Arc::clone(node) }]),
            _ => Err(XPathError::Dynamic { code: "XPTY0004".into(), message: "one node".into() }),
        }
    }
}

/// A host function that evaluates XPath itself.
struct Nested(Arc<XPath>);
impl HostFunction for Nested {
    fn call(&self, arguments: Vec<ItemSequence>) -> Result<Vec<Item>, XPathError> {
        self.0.evaluate(arguments[0].items.first().cloned(), Vec::new())
    }
}

#[test]
fn host_functions() {
    let ctx = StaticContext::new();
    ctx.add_namespace("h".into(), "urn:host".into());
    ctx.register_function("h:twice".into(), 1, Arc::new(Twice)).unwrap();
    ctx.register_function("Q{urn:host}fail".into(), 0, Arc::new(Fail)).unwrap();
    ctx.register_function("h:name".into(), 1, Arc::new(NameOf)).unwrap();
    let inner = XPath::compile("count(*)".into(), StaticContext::new()).unwrap();
    ctx.register_function("h:children".into(), 1, Arc::new(Nested(inner))).unwrap();
    assert_eq!(ctx.register_function("plain".into(), 1, Arc::new(Twice)).unwrap_err().code(), "XQST0045");
    let ctx = Arc::new(ctx_clone(ctx));
    let x = |t: &str| XPath::compile(t.into(), Arc::clone(&ctx)).unwrap();
    assert!(matches!(x("sum(h:twice((1, 20)))").evaluate(None, Vec::new()).unwrap().as_slice(), [Item::Integer { value: 42, .. }]));
    // a reference and a dynamic call reach it too
    assert!(matches!(x("let $f := h:twice#1 return count($f('a'))").evaluate(None, Vec::new()).unwrap().as_slice(), [Item::Integer { value: 2, .. }]));
    let e = x("h:fail()").evaluate(None, Vec::new()).unwrap_err();
    assert_eq!((e.code(), matches!(e, XPathError::Dynamic { .. })), ("HOST0001", true));
    // caught by the XPath around it? XPath 3.1 has no try; the code reaches the host
    let doc = Document::parse(XML.into()).unwrap();
    let v = x("h:name((//a)[2]) ! (if (. instance of node()) then string(@id) else .)").evaluate_document(Arc::clone(&doc), Vec::new()).unwrap();
    assert!(matches!(v.as_slice(), [Item::String { value: a, .. }, Item::String { value: b, .. }] if a == "a" && b == "2"), "{v:?}");
    // a host function that evaluates again, inside the evaluation
    assert!(matches!(x("h:children(/doc)").evaluate_document(Arc::clone(&doc), Vec::new()).unwrap().as_slice(), [Item::Integer { value: 3, .. }]));
    // an unknown arity is the engine's XPST0017
    assert_eq!(XPath::compile("h:twice(1, 2)".into(), Arc::clone(&ctx)).err().unwrap().code(), "XPST0017");
}

fn ctx_clone(c: Arc<StaticContext>) -> StaticContext {
    Arc::try_unwrap(c).ok().expect("the only reference")
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "threads: WASI preview 1 has none (cl plan-0234, tools/green.sh wasm)")]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "threads: a page on wasm32-unknown-unknown has none (cl plan-0559, tools/green.sh js)")]
fn one_handle_from_many_threads() {
    let doc = Document::parse(XML.into()).unwrap();
    let ctx = StaticContext::new();
    ctx.declare_variable("k".into()).unwrap();
    let x = XPath::compile("string-join(//a[@id = $k] ! (string(.), name()), '/'), sum(for $i in 1 to $k * 100 return $i)".into(), ctx).unwrap();
    let run = |k: i64, d: &Arc<Document>| -> String {
        format!("{:?}", x.evaluate_document(Arc::clone(d), vec![Variable { name: "k".into(), value: vec![Item::Integer { value: k, type_name: String::new() }] }]).unwrap())
    };
    let sequential: Vec<String> = (0..8).map(|t| run(1 + t % 2, &doc)).collect();
    std::thread::scope(|s| {
        let hs: Vec<_> = (0..8)
            .map(|t| {
                let (run, doc, expected) = (&run, &doc, &sequential[t as usize]);
                s.spawn(move || {
                    let own = Document::parse(XML.into()).unwrap();
                    for _ in 0..50 {
                        assert_eq!(&run(1 + t % 2, doc), expected);
                        assert_eq!(&run(1 + t % 2, &own), expected);
                    }
                })
            })
            .collect();
        hs.into_iter().for_each(|h| h.join().unwrap());
    });
    // and compiling from many threads at once
    std::thread::scope(|s| {
        for t in 0..8 {
            s.spawn(move || {
                for i in 0..50 {
                    let v = XPath::compile(format!("{t} * {i} + count((1 to {i}))"), StaticContext::new()).unwrap().evaluate(None, Vec::new()).unwrap();
                    assert!(matches!(v.as_slice(), [Item::Integer { value, .. }] if *value == (t * i + i) as i64));
                }
            });
        }
    });
}

/// The kernel lock under load: node-name() clones the document's Rc<str>
/// names, so eight threads over one document race on their counts unless
/// every evaluation is serialized. With kernel::lock a no-op this aborts the
/// process (plan-0213 S3: SIGTRAP in 3 of 3 runs at 8 x 3,000); with it, it
/// passes.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "threads: WASI preview 1 has none (cl plan-0234, tools/green.sh wasm)")]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "threads: a page on wasm32-unknown-unknown has none (cl plan-0559, tools/green.sh js)")]
fn the_kernel_lock_holds_under_load() {
    let doc = Document::parse("<doc><a/><b/><c/></doc>".into()).unwrap();
    let x = XPath::compile("for $i in 1 to 200 return (node-name(/*), /*/* ! node-name(.), name(/*/*[2]))".into(), StaticContext::new()).unwrap();
    std::thread::scope(|s| {
        for _ in 0..8 {
            let (x, doc) = (&x, &doc);
            s.spawn(move || {
                for _ in 0..300 {
                    assert_eq!(x.evaluate_document(Arc::clone(doc), Vec::new()).unwrap().len(), 1000);
                }
            });
        }
    });
}
