//! S2 (plan-0012): the resolved plan over an arena document. The IR here
//! is the CL engine's, as its parser printed it for each expression
//! (tools/emit-qt3-cases.lisp's IR->JSON over PARSE-XPATH, 2026-10-26).

use std::sync::Arc;
use xdm::rt::Item;
use xdm::Document;
use weft_xpath_ir::ir::Ir;
use weft_xpath_ir::json;
use weft_xpath_ir::plan::{compile, CompileError, Expr, Plan, StaticContext};

const DOC: &str = r#"<r><a id="1"><b>x</b><b>y</b></a><a id="2"><b>z</b></a><c/></r>"#;

fn plan(ir: &str) -> Result<Plan, CompileError> {
    compile(&Ir::decode(&json::parse(ir).unwrap()).unwrap(), &StaticContext::default())
}

fn strings(seq: &[Item<'_>]) -> Vec<String> {
    seq.iter().map(|i| i.string_value().unwrap()).collect()
}

/// The document element of D.
fn r(d: &Document) -> Item<'_> {
    Item::Node(d.root_ref().children().next().unwrap())
}

// a/b[1]
const A_B_1: &str = r#"{"h":"path","a":[{"h":"child","a":[{"h":"literal","a":["a"]}]},{"h":"child","a":[{"h":"literal","a":["b"]},{"h":"integer","a":[1]}]}]}"#;
// //b
const DESC_B: &str = r#"{"h":"path","a":[{"h":"root","a":[{"h":"node","a":[]}]},{"h":"descendant-or-self","a":[{"h":"node","a":[]}]},{"h":"child","a":[{"h":"literal","a":["b"]}]}]}"#;

#[test]
fn paths_and_positional_predicates() {
    let d = Document::parse(DOC).unwrap();
    let p = plan(A_B_1).unwrap();
    // [1] counts within each a's own children
    assert_eq!(strings(&p.evaluate(Some(r(&d))).unwrap()), ["x", "z"]);
    let p = plan(DESC_B).unwrap();
    assert_eq!(strings(&p.evaluate_on(&d).unwrap()), ["x", "y", "z"]);
    // @id
    let p = plan(r#"{"h":"path","a":[{"h":"child","a":[{"h":"literal","a":["a"]}]},{"h":"attribute","a":[{"h":"literal","a":["id"]}]}]}"#).unwrap();
    assert_eq!(strings(&p.evaluate(Some(r(&d))).unwrap()), ["1", "2"]);
}

#[test]
fn reverse_axes_count_nearest_first_and_return_document_order() {
    let d = Document::parse(DOC).unwrap();
    let z = d.root_ref().descendants().into_iter().find(|n| n.string_value() == "z" && n.name().is_some_and(|q| q.local.as_ref() == "b")).unwrap();
    // ancestor::*[1] is the parent
    let p = plan(r#"{"h":"path","a":[{"h":"ancestor","a":[{"h":"kind-test","a":[{"h":"element","a":[]}]},{"h":"integer","a":[1]}]},{"h":"attribute","a":[{"h":"literal","a":["id"]}]}]}"#).unwrap();
    assert_eq!(strings(&p.evaluate(Some(Item::Node(z))).unwrap()), ["2"]);
    // ancestor-or-self::node() in document order: root, r, a, b
    let p = plan(r#"{"h":"ancestor-or-self","a":[{"h":"kind-test","a":[{"h":"node","a":[]}]}]}"#).unwrap();
    assert_eq!(p.evaluate(Some(Item::Node(z))).unwrap().len(), 4);
}

#[test]
fn a_constant_subtree_is_folded_and_a_focus_dependent_one_is_not() {
    // (1 to 3)[. gt 1][1]
    let p = plan(r#"{"h":"filter","a":[{"h":"to","a":[{"h":"integer","a":[1]},{"h":"integer","a":[3]}]},{"h":"gt","a":[{"h":"context-item","a":[]},{"h":"integer","a":[1]}]},{"h":"integer","a":[1]}]}"#).unwrap();
    assert!(matches!(p.root(), Expr::Const(_)), "{:?}", p.root());
    assert_eq!(strings(&p.evaluate(None).unwrap()), ["2"]);
    // a/b[1] needs the focus: not folded
    assert!(matches!(plan(A_B_1).unwrap().root(), Expr::Path(_)));
    // 1 div 0 raises: left for evaluation, where the error belongs
    let p = plan(r#"{"h":"div","a":[{"h":"integer","a":[1]},{"h":"integer","a":[0]}]}"#).unwrap();
    assert!(!matches!(p.root(), Expr::Const(_)));
    assert_eq!(p.evaluate(None).unwrap_err().code, "FOAR0001");
}

#[test]
fn names_resolve_statically() {
    // fn:upper-case() — no such arity
    match plan(r#"{"h":"call","ns":"fn","name":"upper-case","a":[]}"#) {
        Err(CompileError::Static(e)) => assert_eq!(e.code, "XPST0017"),
        other => panic!("{other:?}"),
    }
    // an unbound prefix in a type
    match plan(r#"{"h":"instance-of","a":[{"h":"integer","a":[1]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["nope"]},{"h":"literal","a":["integer"]}]}]}]}"#) {
        Err(CompileError::Static(e)) => assert_eq!(e.code, "XPST0081"),
        other => panic!("{other:?}"),
    }
    // fn:transform compiles (plan-0039 S2); with no Transformer in the
    // dynamic context (no `xslt' feature) it is NOT YET when called, named —
    // never a guess; with the runtime compiler, an options map naming no
    // stylesheet is FOXT0002
    let e = plan(r#"{"h":"call","ns":"fn","name":"transform","a":[{"h":"map-ctor","a":[]}]}"#).unwrap().evaluate(None).unwrap_err();
    #[cfg(not(feature = "xslt"))]
    assert_eq!((e.code.as_str(), e.message.as_str()), ("NOTYET", "missing function: fn:transform#1"));
    #[cfg(feature = "xslt")]
    assert_eq!(e.code, "FOXT0002");
    // the context item is absent: XPDY0002 at evaluation
    assert_eq!(plan(A_B_1).unwrap().evaluate(None).unwrap_err().code, "XPDY0002");
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "threads: WASI preview 1 has none (cl plan-0234, tools/green.sh wasm)")]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "threads: a page on wasm32-unknown-unknown has none (cl plan-0559, tools/green.sh js)")]
fn one_plan_serves_several_threads_and_documents() {
    let p = Arc::new(plan(DESC_B).unwrap());
    let handles: Vec<_> = (0..4)
        .map(|i| {
            let p = Arc::clone(&p);
            std::thread::spawn(move || {
                let xml = format!("<r>{}</r>", "<b>q</b>".repeat(i + 1));
                let d = Document::parse(&xml).unwrap();
                p.evaluate_on(&d).unwrap().len()
            })
        })
        .collect();
    let counts: Vec<usize> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(counts, [1, 2, 3, 4]);
}

/// plan-0064 S3 (plan-0049 R-R1): the generated table's FoLanguage::Fo40Only
/// rows are no 3.1 function. The six universe cases that measured it
/// (fn-doc-2, fn-doc-available-1, parse-xml-002/003,
/// parse-xml-fragment-002/003) call doc#2, doc-available#2, parse-xml#2 and
/// parse-xml-fragment#2 and expect XPST0017; with the rows found they were
/// NOT YET (`missing function'). The 3.1 arities and the engine's own rows
/// still resolve.
#[test]
fn a_4_0_only_arity_is_no_3_1_function() {
    let call = |ns: &str, uri: &str, name: &str, n: usize| {
        let args = vec![r#"{"h":"literal","a":["x"]}"#; n].join(",");
        plan(&format!(r#"{{"h":"call","ns":"{ns}","uri":"{uri}","name":"{name}","a":[{args}]}}"#))
    };
    const FN: &str = "http://www.w3.org/2005/xpath-functions";
    const MATH: &str = "http://www.w3.org/2005/xpath-functions/math";
    for (ns, uri, name, n) in [
        ("fn", FN, "doc", 2),
        ("fn", FN, "doc-available", 2),
        ("fn", FN, "parse-xml", 2),
        ("fn", FN, "parse-xml-fragment", 2),
        // rows the 09e401a0 table already held, unmarked
        ("fn", FN, "format-date", 3),
        ("fn", FN, "void", 0),
        ("math", MATH, "e", 0),
        // the five rows cl plan-0080 S3 added at c5cd2e62 (plan-0081 S3),
        // the F&O 4.0 draft of 28 October 2026: no 3.1 function either
        ("fn", FN, "collection", 2),
        ("fn", FN, "uri-collection", 2),
        ("fn", FN, "generate", 2),
        ("fn", FN, "update", 2),
        ("fn", FN, "update", 3),
    ] {
        match call(ns, uri, name, n) {
            Err(CompileError::Static(e)) => assert_eq!(e.code, "XPST0017", "{name}#{n}"),
            Err(CompileError::NotYet { bucket, key }) => panic!("{name}#{n}: not yet ({bucket}: {key}), not XPST0017"),
            Ok(_) => panic!("{name}#{n} resolved in a 3.1 static context"),
        }
    }
    for (name, n) in [("doc", 1), ("doc-available", 1), ("parse-xml", 1), ("parse-xml-fragment", 1), ("string-length", 1)] {
        assert!(call("fn", FN, name, n).is_ok(), "{name}#{n} is 3.1's");
    }
    assert!(weft_xpath_ir::funcs::function_id_31(FN, "transform", 1).is_some(), "fn:transform#1 (both catalogues, arity 1 since cl plan-0054 S1)");
    assert!(weft_xpath_ir::funcs::function_id_31(FN, "doc", 2).is_none());
    assert!(xdm_generated::function_table::function_id(FN, "doc", 2).is_some(), "the row is in the table; the gate is ours");
}

/// plan-0081 S3: the five rows cl plan-0080 added (fn:collection#2,
/// fn:uri-collection#2, fn:generate#2, fn:update#2, #3) are in the table and
/// are no function of a 3.1 static context by name either: function-lookup
/// answers the empty sequence (F&O 3.1 §16.1.1: `Otherwise … the function
/// returns an empty sequence'), as for doc#2, while the 3.1 arities of the
/// collection pair are still found.
#[test]
fn the_28_october_rows_are_not_looked_up_in_3_1() {
    const FN: &str = "http://www.w3.org/2005/xpath-functions";
    let d = Document::parse(DOC).unwrap();
    let exists = |name: &str, n: usize| {
        let ir = format!(
            r#"{{"h":"call","ns":"fn","uri":"{FN}","name":"exists","a":[{{"h":"call","ns":"fn","uri":"{FN}","name":"function-lookup","a":[{{"h":"call","ns":"fn","uri":"{FN}","name":"QName","a":[{{"h":"literal","a":["{FN}"]}},{{"h":"literal","a":["{name}"]}}]}},{{"h":"integer","a":[{n}]}}]}}]}}"#
        );
        strings(&plan(&ir).unwrap().evaluate_on(&d).unwrap())
    };
    for (name, n) in [("collection", 2), ("uri-collection", 2), ("generate", 2), ("update", 2), ("update", 3), ("doc", 2)] {
        assert!(xdm_generated::function_table::function_id(FN, name, n).is_some(), "{name}#{n}: the row is in the table");
        assert_eq!(exists(name, n), ["false"], "function-lookup(fn:{name}, {n})");
    }
    for (name, n) in [("collection", 1), ("uri-collection", 0), ("doc", 1)] {
        assert_eq!(exists(name, n), ["true"], "function-lookup(fn:{name}, {n})");
    }
}

/// plan-0093 S2: since cl 750c870b the export carries a signature row for
/// every function F&O 3.1 declares but fn:error and the ten whose types name
/// a map or an array (cl plan-0087 S3: 94 → 217 rows). A row decides two
/// things here: an argument's conversion before the body runs (XPath 3.1
/// §3.1.5.2) and a named function item's type (§2.5.6.2). Each line below
/// answered otherwise at c5cd2e62, when the function had no row; the last
/// two are the bodies' own checks folded into the rows (temporal_arg's
/// untypedAtomic cast, encoding_arg's empty encoding).
#[test]
fn the_derived_signature_rows_decide_in_3_1() {
    use weft_xpath_ir::xquery::evaluate_text;
    let code = |q: &str| match evaluate_text(q) {
        Err(e) => e.split_whitespace().next().unwrap_or("").to_string(),
        Ok(v) => panic!("{q}: {v}, not an error"),
    };
    // a collation is xs:string: the integer 1 is refused, not looked up (FOCH0002 at c5cd2e62)
    assert_eq!(code("contains('a', 'b', 1)"), "XPTY0004");
    // F&O 3.1's trace#2 label is xs:string, not 4.0's xs:string?
    assert_eq!(code("trace(1, ())"), "XPTY0004");
    for q in [
        "fn:contains#3 instance of function(xs:string?, xs:string?, xs:string) as xs:boolean",
        "fn:hours-from-dateTime#1 instance of function(xs:dateTime?) as xs:integer?",
        "not(fn:hours-from-dateTime#1 instance of function(xs:string) as item()*)",
        // resolved by its table row, not funcs::EXTRA, which hid the row's signature (S3)
        "fn:parse-ietf-date#1 instance of function(xs:string?) as xs:dateTime?",
        // the picture atomized and cast by format-number#2's row (data-manipulation-012 …)
        "format-number(1, <p>0.0</p>) eq '1.0'",
        "timezone-from-dateTime(xs:untypedAtomic('2000-01-01T00:00:00Z')) eq xs:dayTimeDuration('PT0S')",
    ] {
        assert_eq!(evaluate_text(q).as_deref(), Ok("true"), "{q}");
    }
    assert_eq!(code("unparsed-text('x', ())"), "XPTY0004");
}

/// plan-0099 S2: since cl 9ab8fc91 the export carries the ten rows naming a
/// map or an array (cl plan-0096 S2, plan-0093 Q9: 217 → 227), and the
/// port reads the four ItemType cases (plan-0093/port-map-array.patch).
/// Each line answered otherwise at bc5bd94, when the ten had no row: the
/// three items untyped (false), and parse-json's () options taken as absent
/// (1). In 3.1 the options are map(*), so () is refused; F&O 4.0's are
/// map(*)? (plan-0099 S3).
#[test]
fn the_map_and_array_rows_decide_in_3_1() {
    use weft_xpath_ir::xquery::evaluate_text;
    for q in [
        "fn:random-number-generator#0 instance of function() as map(xs:string, item())",
        "fn:parse-json#2 instance of function(xs:string?, map(*)) as item()?",
        "fn:transform#1 instance of function(map(*)) as map(*)",
    ] {
        assert_eq!(evaluate_text(q).as_deref(), Ok("true"), "{q}");
    }
    assert_eq!(evaluate_text("parse-json('1', ())").map_err(|e| e.split_whitespace().next().unwrap_or("").to_string()), Err("XPTY0004".to_string()));
}

/// plan-0099 S3: the first 4.0 static context, on cl's F&O 4.0 signature
/// index (function_signatures_40.rs, cl plan-0096 S2b). A case of the QT4
/// corpus is judged in it; every other in 3.1's. Each pair below is one
/// text answered in each: F&O 4.0's functions are functions (NOT YET where
/// the kernel has no body, not XPST0017), a call converts by 4.0's row, a
/// function item is typed by it, 4.0's implicit casts apply (xs:string to
/// xs:anyURI), fn:compare takes any atomic value. Where the index leaves a
/// row out, a call has no row (unparsed-text#2's encoding: the body decides,
/// FOUT1170 for the missing file) and an item is typed by 3.1's (fn:name#1).
#[test]
fn a_4_0_static_context_reads_the_4_0_index() {
    use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40};
    let first = |r: Result<String, String>| match r {
        Ok(v) => v,
        Err(e) => e.split_whitespace().next().unwrap_or("").to_string(),
    };
    for (q, in_31, in_40) in [
        ("trace(1, ())", "XPTY0004", "1"),
        ("parse-json('1', ())", "XPTY0004", "1"),
        ("collection#1 instance of function(xs:anyURI?) as item()*", "false", "true"),
        ("fn:trace#2 instance of function(item()*, xs:string?) as item()*", "false", "true"),
        ("compare(10, 9)", "XPTY0004", "1"),
        ("compare(1, 'fred')", "XPTY0004", "XPTY0004"),
        // fn:graphemes has had a body since cl plan-0346 G1 and
        // fn:duplicate-values since G6; fn:parse-integer stands for a 4.0
        // function with none (NOT YET)
        ("graphemes('a')", "XPST0017", "a"),
        ("duplicate-values((1, 1))", "XPST0017", "1"),
        ("parse-integer('12')", "XPST0017", "not"),
        ("unparsed-text('x', ())", "XPTY0004", "FOUT1170"),
        ("fn:name#1 instance of function(element(A)?) as xs:string", "true", "true"),
    ] {
        assert_eq!(first(evaluate_text(q)), in_31, "3.1: {q}");
        assert_eq!(first(evaluate_text_40(q)), in_40, "4.0: {q}");
    }
}

/// The 4.0 index is read by binary search on its key (funcs::declared_signature).
/// Since cl's emitter 5 (cl plan-0149; taken by cl plan-0219) it carries
/// every key: 468 and the 82 it left out, LEFT_OUT_SIGNATURES_40 empty.
#[test]
fn the_4_0_index_is_sorted_by_key() {
    use xdm_generated::function_signatures_40::{FUNCTION_SIGNATURES_40, LEFT_OUT_SIGNATURES_40};
    assert!(FUNCTION_SIGNATURES_40.windows(2).all(|w| w[0].0 < w[1].0));
    assert_eq!(FUNCTION_SIGNATURES_40.len(), 550);
    assert!(LEFT_OUT_SIGNATURES_40.is_empty());
}

/// plan-0108 S3: the 4.0 static context on cl plan-0105's widened index. A
/// map:, array:, math: or xs: function reads F&O 4.0's row (its item typed
/// by it), and the index's keys give
/// 4.0's arities where the identity row has 3.1's: fn:concat from 0
/// (plan-0099 Q2: concat#1 resolves; its body is 3.1's, so a sequence
/// argument is still refused), xs:T#0 a function with no body here (NOT
/// YET, where 3.1 says XPST0017).
#[test]
fn the_4_0_context_reads_the_widened_index() {
    use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40};
    let first = |r: Result<String, String>| match r {
        Ok(v) => v,
        Err(e) => e.split_whitespace().next().unwrap_or("").to_string(),
    };
    for (q, in_31, in_40) in [
        // 3.1's table had no row outside fn: until cl's emitter 5, which
        // carries F&O 3.1's map:, array: and math: rows (what plan-0134's
        // CARRIED_31 held, cl plan-0219): their items are typed in 3.1 too,
        // as cl types them
        ("math:pi#0 instance of function() as xs:double", "true", "true"),
        ("map:size#1 instance of function(map(*)) as xs:integer", "true", "true"),
        ("concat()", "XPST0017", ""),
        ("concat#1('a')", "XPST0017", "a"),
        ("concat(('a', 'b'))", "XPST0017", "XPTY0004"),
        ("concat('a', 'b', 'c')", "abc", "abc"),
        ("xs:string#0", "XPST0017", "not"),
        ("xs:string(1)", "1", "1"),
    ] {
        assert_eq!(first(evaluate_text(q)), in_31, "3.1: {q}");
        assert_eq!(first(evaluate_text_40(q)), in_40, "4.0: {q}");
    }
}

/// plan-0108 S2: an absent 4.0 key is `not declared'; until cl's emitter 5
/// a declared one the index could not carry was in LEFT_OUT_SIGNATURES_40
/// with its reason (cl plan-0105), its call converted by plan-0134's
/// carried rows (CARRIED_40, retired at cl plan-0234) and
/// its item typed by 3.1's row. Since emitter 5 (cl plan-0219) nothing is
/// left out: a choice-typed row (hours-from-dateTime#1) and a GNode row
/// (root#1) are 4.0's own, their items typed through types::from_generated
/// (a choice of atomic types as xs:anyAtomicType, a GNode any node) — the
/// same answers. A key 4.0 does not declare (XSLT's copy-of#1) has no row
/// for an item though 3.1 has one. And ItemType::NamedNode keeps the
/// element's name: analyze-string's result is element(fn:analyze-string-result).
#[test]
fn the_left_out_set_and_the_named_node() {
    use xdm_generated::function_signatures_40::{FUNCTION_SIGNATURES_40, LEFT_OUT_SIGNATURES_40};
    use weft_xpath_ir::funcs::{function_id, item_signature, left_out_40};
    use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40};
    const FN: &str = "http://www.w3.org/2005/xpath-functions";
    assert!(LEFT_OUT_SIGNATURES_40.windows(2).all(|w| w[0].0 < w[1].0));
    assert!(LEFT_OUT_SIGNATURES_40.iter().all(|(k, _)| FUNCTION_SIGNATURES_40.binary_search_by(|(c, _)| c.cmp(k)).is_err()));
    let id = |l: &str, n: usize| function_id(FN, l, n, true).unwrap();
    assert!(LEFT_OUT_SIGNATURES_40.is_empty());
    for k in ["hours-from-dateTime", "root", "abs"] {
        assert_eq!(left_out_40(id(k, 1)), None, "{k}");
        assert!(item_signature(id(k, 1), true).is_some(), "{k}");
    }
    let copy_of = id("copy-of", 1);
    assert_eq!(left_out_40(copy_of), None);
    assert!(item_signature(copy_of, false).is_some() && item_signature(copy_of, true).is_none());
    let first = |r: Result<String, String>| match r {
        Ok(v) => v,
        Err(e) => e.split_whitespace().next().unwrap_or("").to_string(),
    };
    for (q, in_31, in_40) in [
        ("fn:hours-from-dateTime#1 instance of function(xs:dateTime?) as xs:integer?", "true", "true"),
        ("hours-from-dateTime(xs:time('10:00:00'))", "XPTY0004", "XPTY0004"),
        ("fn:root#1 instance of function(node()?) as node()?", "true", "true"),
        ("fn:analyze-string#2 instance of function(xs:string?, xs:string) as element(fn:analyze-string-result)", "true", "true"),
        ("fn:analyze-string#2 instance of function(xs:string?, xs:string) as element(fn:other)", "false", "false"),
    ] {
        assert_eq!(first(evaluate_text(q)), in_31, "3.1: {q}");
        assert_eq!(first(evaluate_text_40(q)), in_40, "4.0: {q}");
    }
}

/// plan-0108 S1: since cl's emitter version 4 (cl plan-0105) every key of
/// both signature tables is `prefix:local#arity' and a variadic rule's
/// `prefix:local'; a lookup that still builds `local#arity' compiles and
/// finds nothing. Pinned by the key of every 3.1 row against the id
/// SIGNATURE_INDEX_BY_ID gives it (the two cannot disagree), by known keys
/// in both tables, and by the variadic rule's reader in 3.1 (fn:concat#3's
/// type, item()* params and result had the rule been missed).
#[test]
fn the_signature_keys_are_prefixed() {
    use xdm_generated::function_signatures_40::{FUNCTION_SIGNATURES_40, VARIADIC_SIGNATURES_40};
    use xdm_generated::function_table::{FUNCTION_SIGNATURES, FUNCTION_TABLE, SIGNATURE_INDEX_BY_ID, VARIADIC_SIGNATURES};
    use weft_xpath_ir::funcs::signature_key;
    let mut by_id = 0;
    for (id, i) in SIGNATURE_INDEX_BY_ID.iter().enumerate() {
        if let Some(i) = i {
            assert_eq!(signature_key(id, FUNCTION_TABLE[id].min_arity).as_deref(), Some(FUNCTION_SIGNATURES[*i].0), "id {id}");
            by_id += 1;
        }
    }
    // 226 at emitter 4; emitter 5 (cl plan-0219) carries F&O 3.1's 46
    // map:, array: and math: rows and fn:error's four (plan-0134's
    // CARRIED_31's 50, retired at cl plan-0234) and
    // drops fn:snapshot#0-1, which XSLT declares, not F&O 3.1
    assert_eq!(by_id, 274);
    let abs = weft_xpath_ir::funcs::function_id_31("http://www.w3.org/2005/xpath-functions", "abs", 1).unwrap();
    assert_eq!(signature_key(abs, 1).as_deref(), Some("fn:abs#1"));
    let get = weft_xpath_ir::funcs::function_id("http://www.w3.org/2005/xpath-functions/map", "get", 2, true).unwrap();
    assert_eq!(signature_key(get, 2).as_deref(), Some("map:get#2"));
    assert!(FUNCTION_SIGNATURES_40.iter().any(|(k, _)| *k == "map:get#2"));
    assert_eq!(VARIADIC_SIGNATURES[0].0, "fn:concat");
    assert_eq!(VARIADIC_SIGNATURES_40[0].0, "fn:concat");
    assert_eq!(
        weft_xpath_ir::xquery::evaluate_text("fn:concat#3 instance of function(xs:anyAtomicType?, xs:anyAtomicType?, xs:anyAtomicType?) as xs:string").as_deref(),
        Ok("true")
    );
}

/// plan-0099 S4: cl plan-0089's truth table (docs/investigations/plan-0089/
/// s3-table.tsv in cl, 99 pairs, expectations from XPath 4.0's definition
/// of substantively disjoint), the rows this port's SeqType carries — not a
/// choice, an enumeration, a record, a name union or a typed element test —
/// each with cl's answer (d disjoint, n not), checked both ways.
const DISJOINTNESS_TABLE: &str = "\
xs:integer	xs:string	d
xs:integer*	xs:string*	d
xs:integer?	xs:string?	d
xs:integer	xs:integer+	n
xs:integer	xs:decimal	n
xs:decimal	xs:integer	n
xs:integer	xs:double	d
xs:anyURI	xs:string	d
xs:untypedAtomic	xs:string	d
xs:QName	xs:string	d
xs:QName	xs:NOTATION	d
xs:NCName	xs:token	n
xs:anyAtomicType	xs:integer	n
xs:numeric	xs:integer	n
xs:numeric	xs:string	d
xs:numeric?	xs:dayTimeDuration?	d
xs:numeric?	xs:string*	d
xs:int	xs:negativeInteger	d
xs:integer	empty-sequence()	d
xs:integer?	empty-sequence()	n
xs:error	xs:string	n
xs:error?	xs:integer	d
xs:integer+	xs:string?	d
xs:integer+	xs:integer?	n
xs:integer?	xs:decimal+	n
xs:untypedAtomic	xs:anyAtomicType	n
xs:string	xs:normalizedString	n
xs:integer*	xs:string+	d
xs:double	xs:float	d
xs:hexBinary	xs:base64Binary	d
element()	attribute()	d
element(a)	element(b)	d
element(a)	element(*)	n
element(a)	element()	n
node()	text()	n
element()	document-node()	d
document-node(element(a))	document-node(element(b))	d
document-node(element(a))	document-node()	n
processing-instruction(a)	processing-instruction(b)	d
comment()	text()	d
element(a)	item()	n
node()*	xs:string*	d
element(a)?	element(b)*	d
attribute(a)	attribute(*)	n
namespace-node()	node()	n
attribute(a)	attribute(b)	d
map(xs:integer, node())	map(xs:string, node())	d
array(xs:integer)	array(xs:string)	d
array(xs:integer?)	array(xs:string?)	n
map(*)	array(*)	d
map(xs:integer, xs:string)	map(xs:decimal, xs:anyAtomicType)	n
map(xs:integer, xs:string)	map(xs:integer, xs:integer)	d
map(xs:integer, xs:string?)	map(xs:integer, xs:integer?)	n
map(xs:string, xs:integer)	map(xs:integer, xs:integer)	d
map(*)?	array(*)?	d
array(*)	array(xs:string)	n
array(xs:integer*)	array(xs:string+)	d
map(xs:integer, node())*	map(xs:string, node())*	n
array(xs:integer)+	array(xs:string)+	n
map(*)	function(*)	n
array(*)	function(xs:integer) as item()*	n
array(*)	function(xs:string) as item()*	d
map(*)	function(xs:string) as item()*	n
map(*)	function(element()) as item()*	d
array(*)	function(xs:integer, xs:integer) as item()*	d
function(xs:integer) as item()*	function(xs:string) as item()*	n
function(xs:integer) as item()*	function(xs:integer, xs:integer) as item()*	d
function(*)	function(xs:string) as xs:integer	n
function(xs:integer) as xs:integer	function(xs:integer) as xs:string	n
function(xs:integer) as item()*	xs:integer	d
function(*)	map(*)	n
item()	xs:string	n
item()*	empty-sequence()	n
empty-sequence()	xs:string+	d
empty-sequence()	xs:string?	n
item()+	empty-sequence()	d
";

/// A sequence type of the table's subset, read as this port's SeqType.
fn table_type(text: &str) -> weft_xpath_ir::types::SeqType {
    use weft_xpath_ir::types::{FnSig, ItemT, KindName, KindT, Occ, SeqType};
    fn split_top(s: &str) -> Vec<&str> {
        let (mut depth, mut start, mut out) = (0, 0, Vec::new());
        for (i, c) in s.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    out.push(s[start..i].trim());
                    start = i + 1;
                }
                _ => {}
            }
        }
        out.push(s[start..].trim());
        out.retain(|p| !p.is_empty());
        out
    }
    fn args<'a>(s: &'a str, head: &str) -> Option<&'a str> {
        s.strip_prefix(head)?.strip_prefix('(')?.strip_suffix(')')
    }
    fn name(n: &str) -> Option<KindName> {
        (n != "*").then(|| KindName::Local(n.to_string()))
    }
    fn kind(s: &str) -> KindT {
        if s == "node()" {
            return KindT::AnyNode;
        }
        for (h, k) in [("text", KindT::Text), ("comment", KindT::Comment), ("namespace-node", KindT::Namespace)] {
            if args(s, h) == Some("") {
                return k;
            }
        }
        if let Some(a) = args(s, "element") {
            return KindT::Element(if a.is_empty() { None } else { name(a) });
        }
        if let Some(a) = args(s, "attribute") {
            return KindT::Attribute(if a.is_empty() { None } else { name(a) });
        }
        if let Some(a) = args(s, "processing-instruction") {
            return KindT::Pi(if a.is_empty() { None } else { Some(a.to_string()) });
        }
        if let Some(a) = args(s, "document-node") {
            return KindT::Document(if a.is_empty() { None } else { Some(Box::new(kind(a))) });
        }
        panic!("not a node test of the table's subset: {s}")
    }
    fn item(s: &str) -> Option<ItemT> {
        if s == "empty-sequence()" {
            return None;
        }
        if s == "item()" {
            return Some(ItemT::AnyItem);
        }
        if let Some(local) = s.strip_prefix("xs:") {
            let t = xdm_generated::atomic_types::atomic_type(local).map(|t| t.name).unwrap_or_else(|| match local {
                "numeric" => "numeric",
                "error" => "error",
                other => panic!("an atomic type the table's subset does not name: {other}"),
            });
            return Some(ItemT::Atomic(t));
        }
        if let Some(a) = args(s, "map") {
            return Some(ItemT::Map(match split_top(a)[..] {
                ["*"] => None,
                [k, v] => Some(Box::new((item(k).expect("a key type"), seq(v)))),
                _ => panic!("map({a})"),
            }));
        }
        if let Some(a) = args(s, "array") {
            return Some(ItemT::Array(if a == "*" { None } else { Some(Box::new(seq(a))) }));
        }
        if s == "function(*)" {
            return Some(ItemT::AnyFunction);
        }
        if let Some(rest) = s.strip_prefix("function(") {
            let mut depth = 0;
            let close = rest
                .char_indices()
                .find(|&(_, c)| {
                    depth += (c == '(') as i32 - (c == ')') as i32;
                    depth < 0
                })
                .map(|(i, _)| i)
                .expect("the parameter list closes");
            let result = rest[close + 1..].trim().strip_prefix("as ").expect("a result type");
            return Some(ItemT::Function(Box::new(FnSig { params: split_top(&rest[..close]).into_iter().map(seq).collect(), result: seq(result) })));
        }
        Some(ItemT::Node(kind(s)))
    }
    fn seq(s: &str) -> SeqType {
        let s = s.trim();
        // a typed function test's last occurrence is its result's (no row
        // gives a function test one of its own)
        if s.starts_with("function(") && s != "function(*)" {
            return SeqType { item: item(s), occ: Occ::One };
        }
        let (body, occ) = match s.chars().last() {
            Some('?') => (&s[..s.len() - 1], Occ::Opt),
            Some('*') if !s.ends_with("(*)") => (&s[..s.len() - 1], Occ::Star),
            Some('+') => (&s[..s.len() - 1], Occ::Plus),
            _ => (s, Occ::One),
        };
        SeqType { item: item(body), occ }
    }
    seq(text)
}

#[test]
fn substantive_disjointness_answers_cl_s_truth_table() {
    use weft_xpath_ir::types::substantively_disjoint;
    let mut wrong = Vec::new();
    let mut rows = 0;
    for line in DISJOINTNESS_TABLE.lines() {
        let [a, b, want] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("a row of three columns: {line}") };
        let (a, b, want) = (table_type(a), table_type(b), want == "d");
        rows += 1;
        for (x, y) in [(&a, &b), (&b, &a)] {
            if substantively_disjoint(x, y) != want {
                wrong.push(line.to_string());
                break;
            }
        }
    }
    assert_eq!(rows, 76);
    assert!(wrong.is_empty(), "{} of {rows} rows answered otherwise than cl:\n  {}", wrong.len(), wrong.join("\n  "));
}

/// plan-0099 S4: cl plan-0089's refusal at function coercion, 4.0 only, at
/// this port's two doors (ctx::coerce: an inline or declared function's
/// argument and result; funcs::convert: a built-in's callback), with the
/// texts of cl's booked QT4 movers (plan-0089/s4-qt4-movers.txt; `fn(…)'
/// written `function(…)' for the 3.1 grammar) answered as CL answers them,
/// and as before in 3.1. fn-regex-032 is not here: fn:regex is not yet.
#[test]
fn function_coercion_refuses_a_substantively_disjoint_function_in_4_0() {
    use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40};
    let first = |r: Result<String, String>| match r {
        Ok(v) => v,
        Err(e) => e.split_whitespace().next().unwrap_or("").to_string(),
    };
    let hof_919a = "declare function local:round($x as xs:double) as xs:double { fn:floor($x) }; \
        declare function local:ops() as (function(xs:double) as xs:double)* { (abs#1, local:round#1, function($x as xs:float){$x+1}, round-half-to-even(?, 2)) }; \
        string-join(for $f in local:ops() return string(round-half-to-even($f(xs:decimal('123.456')), 4)), '~')";
    for (q, in_31, in_40) in [
        // every-37, some-37: xs:untypedAtomic? against the predicate's xs:boolean?
        ("every((1, 1, 1), xs:untypedAtomic#1)", "XPST0017", "XPTY0004"),
        ("some((0, 1, 0), xs:untypedAtomic#1)", "XPST0017", "XPTY0004"),
        // fn-replace-117, fn-replace-270, fo-test-fn-replace-011 (cl plan-0107,
        // booked beside these; F&O 4.0's own example, cl errata item 18):
        // lower-case#1's and upper-case#1's xs:string? against $match's
        // xs:untypedAtomic, through fn:replace's choice, FOTY0013 the first
        // alternative's error — in 3.1 the body's atomization (the 3.1 row is
        // xs:string); where it is raised in 4.0, the_replacement_choice_is_read_at_the_4_0_door
        ("fn:replace(\"X\", \".\", lower-case#1)", "FOTY0013", "FOTY0013"),
        ("replace('AND so TO bed', '[A-Za-z]+', upper-case#1, 'i')", "FOTY0013", "FOTY0013"),
        ("replace(\"abracadabra\", \"bra\", upper-case#1)", "FOTY0013", "FOTY0013"),
        ("replace('abc', 'b', 'X')", "aXc", "aXc"),
        // fn-filter-405: $pos as xs:double against the callback's xs:integer
        ("fn:filter(10 to 20, function($it as xs:integer, $pos as xs:double) as xs:boolean { $it gt 12 and $pos instance of xs:double })", "XPTY0004", "XPTY0004"),
        // hof-919a: function($x as xs:float) against function(xs:double)
        (hof_919a, "123.456~123~124.456~123.46", "XPTY0004"),
        // cl plan-0085's open cell, plan-0089's first door
        ("let $g := function($f as function(xs:string) as item()*) { 0 } return $g(function($x as xs:integer) { $x })", "0", "XPTY0004"),
        // controls: a subtype parameter, one arity's function types, a map for xs:string
        ("let $g := function($f as function(xs:integer) as item()*) { 0 } return $g(function($x as xs:decimal) { $x })", "0", "0"),
        ("let $g := function($f as function(function(xs:string) as item()*) as item()*) { 0 } return $g(function($h as function(xs:integer) as item()*) { 1 })", "0", "0"),
        ("let $g := function($f as function(xs:string) as item()*) { 0 } return $g(map { 'a': 1 })", "0", "0"),
        ("every((1, 2), function($x) { $x gt 0 })", "XPST0017", "true"),
    ] {
        assert_eq!(first(evaluate_text(q)), in_31, "3.1: {q}");
        assert_eq!(first(evaluate_text_40(q)), in_40, "4.0: {q}");
    }
}

/// plan-0114 S1, cl plan-0107 S2: fn:replace's $replacement, `(xs:string |
/// fn($match as xs:untypedAtomic, …) as item()?)?', read as written at the
/// 4.0 door (funcs::FUNCTION_CHOICES_40, the one choice F&O 4.0 declares
/// with a function type in it): a function the function alternative
/// refuses — substantively disjoint, or of higher arity — is FOTY0013 at the
/// door, the first alternative's error; one it admits goes on to the body,
/// whose FOTY0013 is its own (it has no callback form yet: plan-0099 Q1).
/// The code is the same either way, so the message says where. In 3.1 the
/// row is xs:string and the body decides everything. fn:regex(…)?replace,
/// the compiled-regex record's field cl agrees with, has no body here.
#[test]
fn the_replacement_choice_is_read_at_the_4_0_door() {
    use xdm_generated::function_signatures_40::FUNCTION_SIGNATURES_40;
    use xdm_generated::function_table::ItemType;
    use weft_xpath_ir::funcs::{function_choice_40, function_id, FUNCTION_CHOICES_40};
    use weft_xpath_ir::plan::FN_NS;
    use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40, evaluate_text_message};
    const DOOR: &str = "the function alternative refuses it";
    let msg = |q: &str, xp40: bool| evaluate_text_message(q, xp40).expect_err(q);
    for q in [
        "replace('2 plus 3', '[0-9]+', format-integer(?, 'w'))",
        "replace('abracadabra', 'bra', upper-case#1)",
        "replace('X', '.', lower-case#1)",
        "replace('AND so TO bed', '[A-Za-z]+', upper-case#1, 'i')",
        "replace('abc', 'z', function($m as xs:integer) { 'X' })",
    ] {
        let m = msg(q, true);
        assert!(m.starts_with("FOTY0013 argument 3: ") && m.contains(DOOR) && m.contains("substantively disjoint"), "4.0, the door: {q}: {m}");
        let m = msg(q, false);
        assert!(m.starts_with("FOTY0013") && !m.contains(DOOR), "3.1, the body: {q}: {m}");
    }
    // higher arity than the alternative's two: refused at the door too
    let m = msg("replace('abc', 'b', function($a, $b, $c) { 'X' })", true);
    assert!(m.starts_with("FOTY0013") && m.contains("of arity 3"), "{m}");
    // admitted at the door: the body's own FOTY0013, in 4.0 as in 3.1
    for q in [
        "replace('abc', 'b', function($m) { 'X' })",
        "replace('abc', 'b', function($m as xs:untypedAtomic, $g) { 'X' })",
        "replace('abc', 'b', function() { 'X' })",
        "replace('abc', 'b', map { 'b': 'X' })",
    ] {
        for xp40 in [false, true] {
            let m = msg(q, xp40);
            assert!(m.starts_with("FOTY0013") && !m.contains(DOOR), "{xp40}: {q}: {m}");
        }
    }
    assert_eq!(evaluate_text_40("replace('abc', 'b', 'X')").as_deref(), Ok("aXc"));
    // the door runs before the body, every position in order: since
    // plan-0134 S2 the left-out key's other positions are converted too
    // (plan-0134's CARRIED_40; since cl plan-0219 the 4.0 index's own row,
    // and CARRIED_40 retired at cl plan-0234), so the first argument's
    // refusal comes
    // first in 4.0 as in 3.1 — cl's door reads positions 1 and 2 first; until
    // plan-0134 this port read the choice alone and answered FOTY0013
    assert_eq!(evaluate_text("replace((1, 2), 'a', upper-case#1)"), Err("XPTY0004".to_string()));
    assert_eq!(evaluate_text_40("replace((1, 2), 'a', upper-case#1)"), Err("XPTY0004".to_string()));
    // the record path: fn:regex is not yet
    assert_eq!(
        evaluate_text_40("fn:regex('[0-9]+')?replace('2 plus 3', format-integer(?, 'w'))"),
        Err("not yet: missing function: fn:regex#1".to_string())
    );
    // the hand-carried rows: exactly fn:replace's, at the position F&O
    // declares $replacement — since cl's emitter 5 a row the 4.0 index
    // carries, its choice xs:string or a function type (cl plan-0219;
    // the left-out key it was before, `choice-type')
    assert_eq!(FUNCTION_CHOICES_40.iter().map(|(k, p, _)| (*k, *p)).collect::<Vec<_>>(), [("fn:replace#3", 2), ("fn:replace#4", 2)]);
    for (k, p, text) in FUNCTION_CHOICES_40 {
        let row = FUNCTION_SIGNATURES_40.iter().find(|(l, _)| l == k).map(|(_, s)| s).unwrap_or_else(|| panic!("{k}: no 4.0 row"));
        assert!(matches!(row.params[*p].item, ItemType::Choice([ItemType::Atomic("string"), ItemType::FunctionTyped { .. }])), "{k}");
        assert!(text.starts_with("(xs:string | fn(") && text.ends_with(")?"), "{text}");
    }
    let replace = |n| function_id(FN_NS, "replace", n, true).unwrap();
    for n in [3, 4] {
        let g = function_choice_40(replace(n), 2).expect("fn:replace's $replacement");
        assert_eq!(g.params.len(), 2);
        assert!(function_choice_40(replace(n), 1).is_none() && function_choice_40(replace(n), 3).is_none());
    }
    assert!(function_choice_40(function_id(FN_NS, "tokenize", 3, true).unwrap(), 2).is_none());
}

/// plan-0114 S2, cl plan-0107 S1: every parameter F&O 4.0 declares with a
/// function test in its type (cl plan-0107/s0-params.tsv, 45; at each arity
/// it reaches, 50 positions), as this port's 4.0 door reads it: 45 by a
/// function-typed row of the 4.0 index — the 16 map: and array: positions
/// among them, read since plan-0108 S3 — so funcs::convert refuses a
/// substantively disjoint callback there before the body (plan-0099 S4);
/// fn:replace's two by the choice (S1); and three left out, none with a
/// body here. Then cl's map: and array: disjoint cells whose function has a
/// body here, XPTY0004 in 4.0 before any call, and in 3.1 as cl answers
/// them (two refused for arity, the position parameter 3.1 lacks).
#[test]
fn the_4_0_door_reads_every_function_typed_parameter() {
    use xdm_generated::function_signatures_40::FUNCTION_SIGNATURES_40;
    use xdm_generated::function_table::ItemType;
    use weft_xpath_ir::funcs::{function_choice_40, function_id, left_out_40};
    use weft_xpath_ir::plan::FN_NS;
    use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_message};
    const BY_ROW: &[(&str, usize)] = &[("array:build#2", 2), ("array:filter#2", 2), ("array:fold-left#3", 3), ("array:fold-right#3", 3), ("array:for-each#2", 2), ("array:for-each-pair#3", 3), ("array:index-where#2", 2), ("array:sort#3", 3), ("array:sort-with#2", 2), ("fn:apply#2", 1), ("fn:contains-subsequence#3", 3), ("fn:do-until#3", 2), ("fn:do-until#3", 3), ("fn:drop-while#2", 2), ("fn:ends-with-subsequence#3", 3), ("fn:every#2", 2), ("fn:filter#2", 2), ("fn:fold-left#3", 3), ("fn:fold-right#3", 3), ("fn:for-each#2", 2), ("fn:for-each-pair#3", 3), ("fn:function-annotations#1", 1), ("fn:function-arity#1", 1), ("fn:function-name#1", 1), ("fn:generate#2", 2), ("fn:highest#3", 3), ("fn:index-where#2", 2), ("fn:lowest#3", 3), ("fn:partial-apply#2", 1), ("fn:partition#2", 2), ("fn:scan#3", 3), ("fn:some#2", 2), ("fn:sort#3", 3), ("fn:sort-with#2", 2), ("fn:starts-with-subsequence#3", 3), ("fn:take-while#2", 2), ("fn:while-do#3", 2), ("fn:while-do#3", 3), ("map:build#2", 2), ("map:build#3", 2), ("map:build#4", 2), ("map:build#3", 3), ("map:build#4", 3), ("map:filter#2", 2), ("map:for-each#2", 2)];
    assert_eq!(BY_ROW.len(), 45);
    assert_eq!(BY_ROW.iter().filter(|(k, _)| k.starts_with("map:") || k.starts_with("array:")).count(), 16);
    for (key, position) in BY_ROW {
        let row = FUNCTION_SIGNATURES_40.iter().find(|(k, _)| k == key).map(|(_, s)| s).unwrap_or_else(|| panic!("{key}: no 4.0 row"));
        assert!(matches!(row.params[position - 1].item, ItemType::FunctionTyped { .. } | ItemType::FunctionWildcard), "{key} position {position}");
    }
    let id = |local, n| function_id(FN_NS, local, n, true).unwrap();
    assert!(function_choice_40(id("replace", 3), 2).is_some() && function_choice_40(id("replace", 4), 2).is_some());
    // the three left out until cl's emitter 5 (gnode; choice-type gnode),
    // carried since (cl plan-0219): a function type over GNodes
    for (local, n) in [("transitive-closure", 2), ("update", 2), ("update", 3)] {
        assert_eq!(left_out_40(id(local, n)), None);
        let row = FUNCTION_SIGNATURES_40.iter().find(|(k, _)| *k == format!("fn:{local}#{n}")).map(|(_, s)| s).unwrap();
        assert!(matches!(row.params[1].item, ItemType::FunctionTyped { params: [p], .. } if p.item == ItemType::GNode), "{local}#{n}");
    }
    let code = |r: Result<String, String>| r.map_err(|e| e.split_whitespace().next().unwrap_or("").to_string());
    for (q, in_31) in [
        ("array:filter([], function($m) as xs:string { 'x' })", Ok("Array([])")),
        ("array:for-each([], function($m, $p as xs:string) { $m })", Err("XPTY0004")),
        ("array:for-each-pair([], [], function($a, $b, $p as xs:string) { 1 })", Err("XPTY0004")),
        ("array:sort([], (), function($m) as map(*) { map { } })", Ok("Array([])")),
        // cl's cell is written map:for-each(map, …), a step on an absent focus here
        ("map:for-each(map { }, function($k as map(*), $v) { 1 })", Ok("")),
    ] {
        let m = evaluate_text_message(q, true).expect_err(q);
        assert!(m.starts_with("XPTY0004") && m.contains("substantively disjoint"), "4.0: {q}: {m}");
        assert_eq!(code(evaluate_text(q)).as_ref().map(|s| s.as_str()).map_err(|e| e.as_str()), in_31, "3.1: {q}");
    }
}

/// plan-0116 S2, cl plan-0112: a built-in record's function field item
/// converts its own arguments to the field's declared types before its body
/// (ctx::record_field_arguments at call_fn), as a dynamic call converts any
/// function item's; function coercion does not wrap an item here, so every
/// route reaches the body through that one conversion. The rows
/// (ctx::RECORD_FIELDS_40) are cl's census of the four engine-built records,
/// F&O 4.0's text; this port builds next and permute, which admit every
/// value, so take's row — cl's sign, random-number-generator(1)?take('x') —
/// is read through the same function for cl's TEST-RECORD-FIELD-ARGUMENTS
/// conversions, though the field is not built (plan-0099 Q1).
#[test]
fn a_record_field_item_converts_its_own_arguments() {
    use xdm::{AtomicValue, Decimal};
    use xdm_generated::function_signatures_40::FUNCTION_SIGNATURES_40;
    use xdm_generated::function_table::ItemType;
    use weft_xpath_ir::ctx::{record_field_arguments, record_field_parameters, Dyn, RECORD_FIELDS_40, RNG_RECORD};
    use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40, evaluate_text_message};
    // the census: 3 + 5 + 1 + 6 fields, each record's producer left out of
    // the 4.0 index as a record until cl's emitter 5, and since (cl
    // plan-0219) its row's result that labeled record by name
    let count = |r: &str| RECORD_FIELDS_40.iter().filter(|(rec, ..)| *rec == r).count();
    assert_eq!(
        [RNG_RECORD, "compiled-regex-record", "parsed-csv-structure-record", "schema-type-record"].map(count),
        [3, 5, 1, 6]
    );
    assert_eq!(RECORD_FIELDS_40.len(), 15);
    for (key, record) in [
        ("fn:random-number-generator#0", RNG_RECORD),
        ("fn:random-number-generator#1", RNG_RECORD),
        ("fn:regex#1", "compiled-regex-record"),
        ("fn:parse-csv#1", "parsed-csv-structure-record"),
        ("fn:csv-doc#1", "parsed-csv-structure-record"),
        ("fn:schema-type#1", "schema-type-record"),
    ] {
        let row = FUNCTION_SIGNATURES_40.iter().find(|(k, _)| *k == key).map(|(_, s)| s).unwrap_or_else(|| panic!("{key}: no 4.0 row"));
        assert!(matches!(row.result.item, ItemType::NamedRecord { local_name, .. } if local_name == record), "{key}");
    }
    // each row read as its text says, but a choice, which no SeqType renders
    for (rec, field, text) in RECORD_FIELDS_40 {
        let inner = text.trim_start_matches('(').strip_prefix("fn(").expect(text);
        let mut depth = 0;
        let close = inner.char_indices().find(|&(_, c)| {
            depth += (c == '(') as i32 - (c == ')') as i32;
            depth < 0
        });
        let list = &inner[..close.expect(text).0];
        let (mut parts, mut depth, mut start) = (Vec::new(), 0, 0);
        for (i, c) in list.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(&list[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        parts.push(&list[start..]);
        let declared: Vec<&str> = parts.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).map(|p| p.split_once(" as ").expect(p).1).collect();
        match record_field_parameters(rec, field) {
            Some(read) => assert_eq!(read, declared.iter().map(|t| table_type(t)).collect::<Vec<_>>(), "{rec}'s {field}"),
            None => assert!(declared.iter().any(|t| t.contains(" | ")), "{rec}'s {field}: only a choice is unread"),
        }
    }
    assert!(record_field_parameters("compiled-regex-record", "replace").is_none() && record_field_parameters("parsed-csv-structure-record", "get").is_none());
    // take's row through the one conversion, under 4.0: cl's take queries
    let d = Dyn::empty();
    d.xp40.set(true);
    let int = |n: i64| Item::Atomic(AtomicValue::Integer(n.into()));
    let take = |v: Vec<Item<'static>>| record_field_arguments(RNG_RECORD, "take", vec![v], &d);
    for (what, v) in [
        ("'x'", vec![Item::Atomic(AtomicValue::string("x"))]),
        ("-1", vec![int(-1)]),
        ("2.5", vec![Item::Atomic(AtomicValue::Decimal(Decimal::parse("2.5").unwrap()))]),
        ("2e0", vec![Item::Atomic(AtomicValue::Double(2.0))]),
        ("()", vec![]),
        ("(1, 2)", vec![int(1), int(2)]),
    ] {
        assert_eq!(take(v).map_err(|e| e.code).err().as_deref(), Some("XPTY0004"), "take({what})");
    }
    let out = take(vec![Item::Atomic(AtomicValue::untyped("2"))]).unwrap_or_else(|e| panic!("take(xs:untypedAtomic('2')): {} {}", e.code, e.message));
    match out[0].as_slice() {
        [Item::Atomic(a)] => assert_eq!((a.type_name(), a.string_value()), ("xs:nonNegativeInteger", "2".to_string())),
        other => panic!("take(xs:untypedAtomic('2')): {other:?}"),
    }
    // the xs:integer 2, relabeled as xs:nonNegativeInteger by 4.0's
    // coercion as cl's RELABEL-ATOMIC does (plan-0116 F1, refused until
    // plan-0121 S1)
    let out = take(vec![int(2)]).unwrap_or_else(|e| panic!("take(2): {} {}", e.code, e.message));
    match out[0].as_slice() {
        [Item::Atomic(a)] => assert_eq!((a.type_name(), a.string_value()), ("xs:nonNegativeInteger", "2".to_string())),
        other => panic!("take(2): {other:?}"),
    }
    // next's and permute's items: their rows' types, the same in 3.1 and 4.0
    for q in [
        "random-number-generator(1)?permute instance of function(item()*) as item()*",
        "random-number-generator(1)?next instance of function() as map(*)",
        "not(random-number-generator(1)?permute instance of function(xs:integer, xs:integer) as item()*)",
    ] {
        assert_eq!(evaluate_text(q).as_deref(), Ok("true"), "3.1: {q}");
        assert_eq!(evaluate_text_40(q).as_deref(), Ok("true"), "4.0: {q}");
    }
    // by every route, permute's body is reached: a direct call, fn:apply, a
    // callback, a partial application
    for q in [
        "count(random-number-generator(1)?permute(('x', 1, 2.5)))",
        "count(apply(random-number-generator(1)?permute, [('x', 1, 2.5)]))",
        "count(random-number-generator(1)?permute(?)(('x', 1, 2.5)))",
        "count(for-each(('x', 1, 2.5), random-number-generator(1)?permute))",
    ] {
        assert_eq!(evaluate_text(q).as_deref(), Ok("3"), "3.1: {q}");
        assert_eq!(evaluate_text_40(q).as_deref(), Ok("3"), "4.0: {q}");
    }
    // take, built under 4.0 since plan-0121 S2, refuses 'x' at the meet; 3.1's
    // map has no take; the other producers NOT YET
    assert_eq!(evaluate_text_message("random-number-generator(1)?take('x')", true), Err("XPTY0004 xs:string where nonNegativeInteger is required".to_string()));
    assert_eq!(evaluate_text_message("random-number-generator(1)?take('x')", false), Err("XPTY0004 a dynamic call's target is 0 items, not one function".to_string()));
    for (q, key) in [("regex('a')?replace('cat', 1)", "fn:regex#1"), ("parse-csv('a,b')?get(xs:untypedAtomic('1'), 2)", "fn:parse-csv#1"), ("schema-type(xs:QName('xs:integer'))?matches(())", "fn:schema-type#1")] {
        assert_eq!(evaluate_text_40(q), Err(format!("not yet: missing function: {key}")), "{q}");
        assert_eq!(evaluate_text(q), Err("XPST0017".to_string()), "{q}");
    }
}

#[test]
fn the_4_0_coercion_relabels_a_value_inside_the_derived_type() {
    use xdm::{AtomicValue, Decimal};
    use weft_xpath_ir::funcs::{cast_atomic, relabel};
    use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40};
    // xpath-40@2026-10-28#id-item-coercion-rules: `If R is derived from some
    // primitive atomic type P, then J is relabeled as an instance of R if …
    // J is an instance of P. J is not an instance of R. The datum of J is
    // within the value space of R' (plan-0121 S1, cl's RELABEL-ATOMIC)
    let dec = |s: &str| AtomicValue::Decimal(Decimal::parse(s).unwrap());
    let is = |a: &AtomicValue, t: &str| relabel(a, t).map(|r| (r.type_name().to_string(), r.string_value()));
    let int = |n: i64| AtomicValue::Integer(n.into());
    assert_eq!(is(&int(3), "unsignedByte"), Some(("xs:unsignedByte".into(), "3".into())));
    assert_eq!(is(&int(256), "unsignedByte"), None);
    assert_eq!(is(&int(0), "positiveInteger"), None);
    // decimal -> integer is the same rule: P is xs:decimal
    assert_eq!(is(&dec("1.0"), "integer"), Some(("xs:integer".into(), "1".into())));
    assert_eq!(is(&dec("3.0"), "positiveInteger"), Some(("xs:positiveInteger".into(), "3".into())));
    // `Relabeling is not the same as casting': the cast truncates, collapses,
    // drops the months, and each changes the datum
    assert_eq!(is(&dec("2.5"), "integer"), None);
    assert_eq!(is(&AtomicValue::string(" a"), "token"), None);
    assert_eq!(is(&AtomicValue::string(" John "), "ID"), None);
    let dur = |s: &str| cast_atomic(AtomicValue::string(s), "duration").unwrap();
    assert_eq!(is(&dur("P1Y"), "dayTimeDuration"), None);
    assert_eq!(is(&dur("PT1H"), "dayTimeDuration"), Some(("xs:dayTimeDuration".into(), "PT1H".into())));
    assert_eq!(is(&AtomicValue::string("abc"), "NCName"), Some(("xs:NCName".into(), "abc".into())));
    let derived = cast_atomic(int(3), "byte").unwrap();
    assert_eq!(is(&derived, "unsignedByte"), Some(("xs:unsignedByte".into(), "3".into())));
    // not a derived type, or another primitive, or dateTimeStamp (NOT YET)
    assert_eq!(is(&int(3), "decimal"), None);
    assert_eq!(is(&AtomicValue::Double(3.0), "integer"), None);
    assert_eq!(is(&cast_atomic(AtomicValue::string("2026-01-01T00:00:00Z"), "dateTime").unwrap(), "dateTimeStamp"), None);
    // by every route under 4.0; 3.1 refuses each as before (QT4
    // DynamicFunctionCall-080, -087, K-SeqRemoveFunc-25a, Lookup-118a,
    // UnaryLookup-018a)
    for (q, at40) in [
        ("function($x as xs:positiveInteger) { $x }(5) instance of xs:positiveInteger", Ok("true")),
        ("let $f := function($in as xs:positiveInteger) as xs:negativeInteger { -$in } return $f(5) instance of xs:negativeInteger", Ok("true")),
        ("for-each(3.0, function($x as xs:unsignedByte) { $x }) instance of xs:unsignedByte", Ok("true")),
        ("string-join(remove(('a', 'b', 'c'), 1.0), ',')", Ok("b,c")),
        ("(['a', 'b', 'c'], ['b', 'c', 'd'])?(1.0) => string-join(',')", Ok("a,b")),
        ("['a', 'b', 'c'](2.0)", Ok("b")),
        ("(['a', 'b'], ['b', 'c'])[?(1.0) = 'a'] => count()", Ok("1")),
        ("function($x as xs:positiveInteger) { $x }(-3)", Err("XPTY0004")),
        ("function($x as xs:integer) { $x }(2.5)", Err("XPTY0004")),
        ("remove(('a', 'b', 'c'), 2.5)", Err("XPTY0004")),
        ("['a', 'b', 'c']?(2.5)", Err("XPTY0004")),
        ("function($x as xs:token) { $x }(' a')", Err("XPTY0004")),
    ] {
        assert_eq!(evaluate_text_40(q), at40.map(str::to_string).map_err(str::to_string), "4.0: {q}");
        assert_eq!(evaluate_text(q), Err("XPTY0004".to_string()), "3.1: {q}");
    }
}

#[test]
fn random_number_generator_takes_under_4_0() {
    use weft_xpath_ir::ctx::splitmix;
    use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40, evaluate_text_message};
    // cl's TEST-RECORD-FIELD-ARGUMENTS (+RECORD-FIELD-ARGUMENT-CELLS+, cl
    // plan-0112), all 14 under 4.0: the 10 take queries as cl answers them,
    // through the meet (plan-0116 S2) and the relabel (plan-0121 S1); the 4
    // regex, CSV and schema-type queries NOT YET, no producer here
    for (q, want) in [
        ("random-number-generator(1)?take('x')", Err("XPTY0004")),
        ("random-number-generator(1)?take(-1)", Err("XPTY0004")),
        ("random-number-generator(1)?take(2.5)", Err("XPTY0004")),
        ("random-number-generator(1)?take(())", Err("XPTY0004")),
        ("apply(random-number-generator(1)?take, ['x'])", Err("XPTY0004")),
        ("for-each('x', random-number-generator(1)?take)", Err("XPTY0004")),
        ("random-number-generator(1)?take(?)('x')", Err("XPTY0004")),
        ("random-number-generator(1)?next()?take('x')", Err("XPTY0004")),
        ("count(random-number-generator(1)?take(xs:untypedAtomic('2')))", Ok("2")),
        ("count(random-number-generator(1)?take(2))", Ok("2")),
        ("regex('a')?replace('cat', 1)", Err("not yet: missing function: fn:regex#1")),
        ("regex('a')?replace('cat', 'o')", Err("not yet: missing function: fn:regex#1")),
        ("parse-csv('a,b')?get(xs:untypedAtomic('1'), 2)", Err("not yet: missing function: fn:parse-csv#1")),
        ("schema-type(xs:QName('xs:integer'))?matches(())", Err("not yet: missing function: fn:schema-type#1")),
    ] {
        assert_eq!(evaluate_text_40(q), want.map(str::to_string).map_err(str::to_string), "{q}");
    }
    // each wrong one refused by the conversion, not by an absent field
    for (q, msg) in [
        ("random-number-generator(1)?take(-1)", "XPTY0004 xs:integer where nonNegativeInteger is required"),
        ("random-number-generator(1)?take(2.5)", "XPTY0004 xs:decimal where nonNegativeInteger is required"),
        ("for-each('x', random-number-generator(1)?take)", "XPTY0004 xs:string where nonNegativeInteger is required"),
    ] {
        assert_eq!(evaluate_text_message(q, true), Err(msg.to_string()), "{q}");
    }
    // F&O 4.0's take: `The first number is the value of the number entry,
    // and every further number is the number entry of the random number
    // generator obtained by calling the next function of the generator that
    // delivered the previous number'
    for q in [
        "let $r := random-number-generator(1) return deep-equal($r?take(3), ($r?number, $r?next()?number, $r?next()?next()?number))",
        "let $r := random-number-generator('abc')?next() return deep-equal($r?take(2), ($r?number, $r?next()?number))",
        "random-number-generator(1)?take instance of function(xs:nonNegativeInteger) as xs:double*",
        "empty(random-number-generator(1)?take(0))",
        "count(random-number-generator(1)?take(2.0)) eq 2",
        "string-join(map:keys(random-number-generator(1)), ' ') eq 'number next permute take'",
    ] {
        assert_eq!(evaluate_text_40(q).as_deref(), Ok("true"), "{q}");
    }
    // the stream is cl's %SPLITMIX-STEP: from cl's state for the seed 1 (its
    // own integer), the numbers cl's take(3) answers (plan-0121/s2-cl-probes.txt);
    // the seed's state is the implementation-dependent half (F3)
    let (mut s, mut out) = (1u64, Vec::new());
    for _ in 0..3 {
        let (n, o) = splitmix(s);
        s = n;
        out.push(((o >> 11) as f64 / (1u64 << 53) as f64).to_string());
    }
    assert_eq!(out, ["0.5665615751722809", "0.7457817572627011", "0.9710027535867962"]);
    // 3.1's record has three entries and no more
    assert_eq!(evaluate_text("string-join(map:keys(random-number-generator(1)), ' ')").as_deref(), Ok("number next permute"));
    assert_eq!(evaluate_text("random-number-generator(1)?take(2)"), Err("XPTY0004".to_string()));
    // past the kernel's materialization limit, XPDY0130, not an allocation
    assert!(evaluate_text_message("random-number-generator(1)?take(20000000)", true).unwrap_err().starts_with("XPDY0130 "));
}

#[test]
fn random_number_generator_seeds_as_cl() {
    use xdm::bigint::Int;
    use xdm::{AtomicValue as A, Decimal};
    use weft_xpath_ir::ctx::{cl_seed_form, rng_seed_state};
    use weft_xpath_ir::xquery::evaluate_text_message;
    let doc = |f: &str| xdm::host::read_text(format!("{}/tests/data/plan-0127/{f}", env!("CARGO_MANIFEST_DIR"))).expect(f);
    // cl's %RNG-SEED-STATE (src/fn/number.lisp): an integer, derived or
    // whole, is its own state mod 2^64, no hash
    for (a, state) in [
        (A::Integer(Int::from(1)), 1),
        (A::Integer(Int::from(-1)), u64::MAX),
        (A::Integer(Int::parse("18446744073709551617").unwrap()), 1),
        (A::Integer(Int::parse("-18446744073709551615").unwrap()), 1),
        (A::Decimal(Decimal::new(20, 1)), 2),
        (A::DerivedInteger(Int::from(5), xdm::value::IntType::Byte), 5),
    ] {
        assert_eq!(rng_seed_state(Some(&a)), state, "{a:?}");
    }
    // THE CELLS (plan-0127/cells.tsv): each against cl's answer at ebf5954a
    // (s1-cl-probes.txt), the port's error by its code; the empty and
    // absent seeds are current-dateTime()'s (their numbers rest on the
    // instant, which cl's probe pinned and this test does not: their
    // equalities are asked instead). The 21 that differ, each by name: the
    // durations, whose cl state is a heap address (F1)
    let cl: std::collections::HashMap<(String, String, String), String> = doc("s1-cl-probes.txt")
        .lines()
        .filter_map(|l| l.strip_prefix("CELL\t"))
        .map(|l| {
            let f: Vec<&str> = l.splitn(4, '\t').collect();
            let a = match f[3].strip_prefix("OK ") {
                Some("TRUE") => "true".to_string(),
                Some("FALSE") => "false".to_string(),
                Some(x) => x.to_string(),
                None => f[3].split('[').nth(1).and_then(|c| c.split(']').next()).expect("a code").to_string(),
            };
            ((f[0].to_string(), f[1].to_string(), f[2].to_string()), a)
        })
        .collect();
    let (mut agree, mut differ) = (0, Vec::new());
    for l in doc("cells.tsv").lines() {
        let f: Vec<&str> = l.splitn(4, '\t').collect();
        let (seed, v, cell, q) = (f[0], f[1], f[2], f[3]);
        if (seed == "()" || seed == "<none>") && cell != "eq-cdt" {
            continue;
        }
        let port = match evaluate_text_message(q, v == "4.0") {
            Ok(s) => s,
            Err(e) => e.split(' ').next().unwrap().to_string(),
        };
        if port == cl[&(seed.to_string(), v.to_string(), cell.to_string())] {
            agree += 1;
        } else {
            differ.push(format!("{seed} {v} {cell}"));
        }
    }
    // (permute walks from the advanced state, as cl's: S2b)
    let known = |d: &String| d.starts_with("xs:duration(") || d.starts_with("xs:dayTimeDuration(") || d.starts_with("xs:yearMonthDuration(");
    assert!(differ.iter().all(known), "differ from cl: {:?}", differ.iter().filter(|d| !known(d)).collect::<Vec<_>>());
    assert_eq!((agree, differ.len()), (375, 21));
    // THE FORMS (s1-cl2-probes.txt): 231 seeds' numbers under 4.0 against
    // cl's; the 8 that differ, by name: cl's boxed decimals, a
    // representation this port does not keep (F2), and xs:dateTimeStamp
    // (no value of its own here, plan-0121 F4)
    let boxed = ["xs:decimal('1.5')", "xs:decimal('1.50')", "3 div 2", "1.5 + 0", "xs:decimal(1.5e0)", "1 div 3", "xs:decimal(xs:untypedAtomic('0.5'))", "xs:dateTimeStamp('2026-11-09T10:00:00Z')"];
    let mut seen = std::collections::HashSet::new();
    let (mut agree, mut differ) = (0, Vec::new());
    let probes = doc("s1-cl2-probes.txt");
    for l in probes.lines() {
        let Some(l) = l.strip_prefix("ANS\t") else { continue };
        let (seed, a) = l.split_once('\t').unwrap();
        if seed.starts_with("current-") || !seen.insert(seed) {
            continue;
        }
        let port = evaluate_text_message(&format!("string(random-number-generator({seed})?number)"), true);
        if port.as_deref() == Ok(a.strip_prefix("OK ").unwrap_or(a)) {
            agree += 1;
        } else {
            differ.push(seed);
        }
    }
    assert_eq!(differ, boxed, "the forms that differ from cl's");
    assert_eq!(agree, 231 - 2 - 8);
    // SBCL's PRIN1 of 6,599 floats by bit pattern (s1-floats.tsv): ties,
    // subnormals and the fixed/exponent decades among them
    for l in doc("s1-floats.tsv").lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let bits = u64::from_str_radix(f[1], 16).unwrap();
        let a = if f[0] == "D" { A::Double(f64::from_bits(bits)) } else { A::Float(f32::from_bits(bits as u32)) };
        assert_eq!(cl_seed_form(&a).as_deref(), Some(f[2]), "{l}");
    }
    // cl's printed forms by the pretty printer's two rules: a structure flat
    // in 80 columns (QName('', 'a'), 79), else a slot a line; an octet
    // vector filled under its first element
    let q = |ns: &str, local: &str| A::QName(xdm::QName::new(Some(ns), None, local));
    assert_eq!(cl_seed_form(&q("", "a")).unwrap(), "#S(CL-XML-VOCABULARIES/FN:XPATH-QNAME :NAMESPACE \"\" :LOCAL-NAME \"a\" :PREFIX \"\")");
    assert_eq!(cl_seed_form(&q("http://x", "a")).unwrap(), "#S(CL-XML-VOCABULARIES/FN:XPATH-QNAME\n   :NAMESPACE \"http://x\"\n   :LOCAL-NAME \"a\"\n   :PREFIX \"\")");
    let hex = |h: &str| A::HexBinary((0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect::<Vec<_>>().into());
    assert_eq!(cl_seed_form(&hex("6464FF000063000AC8")).unwrap(), "#S(CL-XML-VOCABULARIES/TYPES:HEX-BINARY :OCTETS #(100 100 255 0 0 99 0 10 200))");
    assert_eq!(
        cl_seed_form(&hex("8299FF0A646364FF63C80A64FF6300FF63C8FF0AC8")).unwrap(),
        "#S(CL-XML-VOCABULARIES/TYPES:HEX-BINARY\n   :OCTETS #(130 153 255 10 100 99 100 255 99 200 10 100 255 99 0 255 99 200\n             255 10 200))"
    );
    // strings by their code points, PRIN1'd; the typed values; booleans
    assert_eq!(cl_seed_form(&A::string("a\"b\\c")).unwrap(), "\"a\\\"b\\\\c\"");
    assert_eq!(rng_seed_state(Some(&A::string("été"))), 0xF763_B5CB_C818_C6FB);
    assert_eq!(cl_seed_form(&A::String("a b".into(), xdm::value::StrType::Token)).unwrap(), "#<xs:TOKEN \"a b\">");
    assert_eq!(cl_seed_form(&A::Boolean(true)).unwrap(), ":TRUE");
    // a decimal as cl's literal, its ratio in lowest terms
    assert_eq!(cl_seed_form(&A::Decimal(Decimal::new(-25, 2))).unwrap(), "-1/4");
    // no seed, or an empty one, is the seed current-dateTime()
    for q in [
        "random-number-generator(())?number eq random-number-generator(current-dateTime())?number",
        "random-number-generator()?number eq random-number-generator(current-dateTime())?number",
    ] {
        assert_eq!(evaluate_text_message(q, false).as_deref(), Ok("true"), "{q}");
    }
}

/// plan-0142: the seed's state is its VALUE, as cl plan-0141 made it — a
/// duration `#<xs:KIND "CANONICAL">', a non-whole decimal its ratio however
/// made — every cell of plan-0142/cells.tsv against cl af673039's answer
/// (s1-cl-probes.txt), the state and form by seed.
#[test]
fn random_number_generator_seeds_by_value_as_cl() {
    use xdm::duration::{DurKind, DurationValue};
    use xdm::AtomicValue as A;
    use weft_xpath_ir::ctx::{cl_seed_form, rng_seed_state};
    use weft_xpath_ir::xquery::{evaluate_text_message, evaluate_text_then};
    let doc = |f: &str| xdm::host::read_text(format!("{}/tests/data/plan-0142/{f}", env!("CARGO_MANIFEST_DIR"))).expect(f);
    // cl's answers: each cell's, and the state and form of the seed its
    // number cell handed %RNG-SEED-STATE (an integer's form `<integer>')
    let (mut cl, mut seed) = (std::collections::HashMap::new(), std::collections::HashMap::new());
    let mut cur: Option<(String, String)> = None;
    for l in doc("s1-cl-probes.txt").lines() {
        let f: Vec<&str> = l.split('\t').collect();
        match f[0] {
            "CELL" => {
                let a = match f[4].strip_prefix("OK ") {
                    Some(x) => x.to_string(),
                    None => f[4].split('[').nth(1).and_then(|c| c.split(']').next()).expect("a code").to_string(),
                };
                cl.insert((f[1].to_string(), f[2].to_string(), f[3].to_string()), a);
                cur = (f[3] == "number").then(|| (f[1].to_string(), f[2].to_string()));
            }
            "SEED" if cur.is_some() => {
                seed.entry(cur.clone().unwrap().0).or_insert((u64::from_str_radix(f[4], 16).unwrap(), f[3].replace('|', "\n")));
            }
            _ => {}
        }
    }
    let (mut agree, mut differ) = (0, Vec::new());
    for l in doc("cells.tsv").lines() {
        let f: Vec<&str> = l.splitn(4, '\t').collect();
        let (s, v, cell, q) = (f[0], f[1], f[2], f[3]);
        // the empty seed's numbers rest on the instant, which cl's probe
        // pinned and this test does not (plan-0127's pin asks its equality)
        if s == "()" {
            continue;
        }
        let ok = if cell == "state" {
            let (state, form) = &seed[s];
            let port = evaluate_text_then(s, v == "4.0", &|items: &[Item<'_>]| {
                let Some(Item::Atomic(a)) = items.first() else { panic!("{s}: one atomic seed") };
                format!("{}\t{}", rng_seed_state(Some(a)), cl_seed_form(a).unwrap())
            })
            .unwrap();
            let (ps, pf) = port.split_once('\t').unwrap();
            ps == state.to_string() && (form == "<integer>" || pf == form)
        } else {
            let port = match evaluate_text_message(q, v == "4.0") {
                Ok(a) => a,
                Err(e) => e.split(' ').next().unwrap().to_string(),
            };
            port == cl[&(s.to_string(), v.to_string(), cell.to_string())]
        };
        if ok {
            agree += 1;
        } else {
            differ.push(format!("{s} {v} {cell}"));
        }
    }
    // xs:dateTimeStamp alone differs: no value of its own here (plan-0121
    // F4, plan-0127 F5); every duration and boxed decimal agrees
    let stamp = |d: &String| d.starts_with("xs:dateTimeStamp(");
    assert!(differ.iter().all(stamp), "differ from cl: {:?}", differ.iter().filter(|d| !stamp(d)).collect::<Vec<_>>());
    assert_eq!((agree, differ.len()), (680 - 10 - 9, 9));
    // cl-seed-strings.md's durations, form and state: the type kept (David
    // 56), the canonical value quoted, a zero yearMonthDuration P0M
    let dur = |months: i64, nanos: i128, kind: DurKind| A::Duration(DurationValue { months, nanos, kind });
    for (a, form, state) in [
        (dur(14, (3 * 86_400 + 4 * 3600 + 5 * 60 + 6) * 1_000_000_000 + 500_000_000, DurKind::Duration), "#<xs:DURATION \"P1Y2M3DT4H5M6.5S\">", 0x0269_E6CF_C75F_832B),
        (dur(0, 26 * 3600 * 1_000_000_000, DurKind::DayTime), "#<xs:DAYTIMEDURATION \"P1DT2H\">", 0xD52D_3077_9A34_C8FD),
        (dur(0, -1_500_000_000, DurKind::DayTime), "#<xs:DAYTIMEDURATION \"-PT1.5S\">", 0x48BA_56F4_68F9_B804),
        (dur(14, 0, DurKind::YearMonth), "#<xs:YEARMONTHDURATION \"P1Y2M\">", 0x1120_BC17_9A23_E5C1),
        (dur(0, 0, DurKind::YearMonth), "#<xs:YEARMONTHDURATION \"P0M\">", 0x1F4B_433F_7B95_B691),
    ] {
        assert_eq!(cl_seed_form(&a).as_deref(), Some(form));
        assert_eq!(rng_seed_state(Some(&a)), state, "{form}");
    }
    // one value, one generator: equal durations and decimals however made
    for q in [
        "random-number-generator(xs:dayTimeDuration('PT26H'))?number eq random-number-generator(xs:dayTimeDuration('PT13H') * 2)?number",
        "random-number-generator(xs:duration('P14M'))?number eq random-number-generator(xs:duration('P1Y2M'))?number",
        "random-number-generator(1.5)?number eq random-number-generator(3 div 2)?number",
    ] {
        assert_eq!(evaluate_text_message(q, true).as_deref(), Ok("true"), "{q}");
    }
}

/// plan-0151: fn:sum casts an xs:untypedAtomic to xs:double, FORG0001 when
/// it is none (F&O 3.1 §14.4.5; cl's answer), in both tiers — the
/// interpreter's call and the compiled tier's entry, rt::fn_sum — and
/// returns $zero as it is; every cell of plan-0151/cells.tsv against cl.
#[test]
fn sum_casts_untyped_atomic_as_cl() {
    use xdm::AtomicValue as A;
    use weft_xpath_ir::xquery::evaluate_text_message;
    let doc = |f: &str| xdm::host::read_text(format!("{}/tests/data/plan-0151/{f}", env!("CARGO_MANIFEST_DIR"))).expect(f);
    let cl: std::collections::HashMap<String, String> = doc("s1-cl-probes.txt")
        .lines()
        .filter_map(|l| l.strip_prefix("CELL\t"))
        .map(|l| {
            let (id, a) = l.split_once('\t').unwrap();
            let a = match a.strip_prefix("OK ") {
                Some(x) => x.to_string(),
                None => a.split("err:").nth(1).expect("a code")[..8].to_string(),
            };
            (id.to_string(), a)
        })
        .collect();
    let (cells, mut differ) = (doc("cells.tsv"), Vec::new());
    for l in cells.lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let port = match evaluate_text_message(f[4], f[1] == "4.0") {
            Ok(a) => a,
            Err(e) => e.split(' ').next().unwrap().to_string(),
        };
        if port != cl[f[0]] {
            differ.push(f[0]);
        }
    }
    // the three left are F&O 4.0's min/max keeping an integer or decimal
    // (Issue 866), not this reading: plan-0151 F1
    assert_eq!(differ, ["min#1/M/4.0", "min#1/MD/4.0", "max#1/M/4.0"]);
    // the compiled tier's entry, as the emitted code calls it
    let u = |s: &str| Item::Atomic(A::UntypedAtomic(s.into()));
    for args in [vec![u("abc")], vec![Item::Atomic(A::Integer(xdm::bigint::Int::from(1))), u("abc")]] {
        assert_eq!(xdm::rt::fn_sum(&args).err().map(|e| e.code), Some("FORG0001".into()));
    }
    let two = [u("2")];
    let r = xdm::rt::fn_sum(&two).unwrap();
    assert!(matches!(r.as_slice(), [Item::Atomic(A::Double(x))] if *x == 2.0));
    // $zero is returned as it is, uncast
    assert_eq!(evaluate_text_message("sum((), xs:untypedAtomic('abc')) instance of xs:untypedAtomic", false).as_deref(), Ok("true"));
}

/// plan-0134 S2: no built-in reaches its body without its declared
/// signature's conversion — every declared row's parameters resolved (the
/// export's index, else the rows carried beside it), a partial
/// application's fixed arguments converted when it is made, a map's and an
/// array's call by map:get's and array:get's parameter, the compiled tier's
/// kernel entries by F&O 3.1's row; each a pin the census found BAD
/// (docs/investigations/plan-0134/mechanisms.tsv), and the identity elided.
#[test]
fn call_boundary_conversion_is_unconditional() {
    use xdm::rt::{self, coerce, Item as I};
    use xdm::AtomicValue as A;
    use xdm_generated::function_signatures_40::{FUNCTION_SIGNATURES_40, LEFT_OUT_SIGNATURES_40};
    use xdm_generated::function_table::{FoLanguage, FUNCTION_TABLE};
    use weft_xpath_ir::funcs::{params, signature_key};
    use weft_xpath_ir::xquery::evaluate_text_message;
    let code = |q: &str, xp40: bool| -> String {
        match evaluate_text_message(q, xp40) {
            Ok(v) => v,
            Err(e) => e.split(' ').next().unwrap_or("").to_string(),
        }
    };
    let both = |q: &str, want: &str| {
        assert_eq!(code(q, false), want, "3.1: {q}");
        assert_eq!(code(q, true), want, "4.0: {q}");
    };
    // (a) a 3.1 map:/array:/math: row (carried by plan-0134's CARRIED_31
    // until cl's emitter 5 carried it; that table retired at cl plan-0234):
    // the position
    // cast to xs:integer, the empty sequence refused where xs:double is one
    for q in ["array:get([1, 2, 3], xs:untypedAtomic('2'))", "array:get([1, 2, 3], <a>2</a>)", "array:put([1, 2, 3], xs:untypedAtomic('2'), 9)?2", "array:subarray([1, 2, 3], xs:untypedAtomic('2'))?1"] {
        assert_eq!(code(q, false), if q.contains("put") { "9" } else { "2" }, "{q}");
    }
    assert_eq!(code("math:atan2((), 1)", false), "XPTY0004");
    assert_eq!(code("array:sort([1], 2)", false), "XPTY0004");
    // (b) fn:error's rows, left out of the 3.1 index for their return type
    assert_eq!(code("error(xs:untypedAtomic('a'))", false), "XPTY0117");
    assert_eq!(code("error(true#0)", false), "FOTY0013");
    assert_eq!(code("error(QName('', 'a'), 2)", false), "XPTY0004");
    assert_eq!(code("error(QName('', 'a'), ())", false), "XPTY0004");
    // (c) a 4.0 key once left out (carried by plan-0134's CARRIED_40 until
    // emitter 5; retired at cl plan-0234): a choice coerced in
    // its alternatives' order, the first failure's code
    assert_eq!(code("timezone-from-dateTime(xs:untypedAtomic('2026-01-02T12:00:00Z'))", true), "PT0S");
    assert_eq!(code("timezone-from-dateTime(<a>2026-01-02T12:00:00+01:00</a>)", true), "PT1H");
    for q in ["parse-xml(true#0)", "unparsed-text(true#0, 'utf-8')", "random-number-generator(true#0)", "format-number(true#0, '0', ())"] {
        assert_eq!(code(q, true), "FOTY0013", "{q}");
    }
    // (xs:string | map(*))? given a function item: xs:string's attempt
    // FOTY0013 (atomizing it), map(*)'s XPTY0004 — the first attempt's code
    assert_eq!(code("unparsed-text('a.txt', true#0)", true), "FOTY0013");
    // (d) a partial application's fixed arguments, converted when it is made
    both("let $f := substring(?, 'x') return count($f)", "XPTY0004");
    both("let $f := array:get(?, true#0) return count($f)", "FOTY0013");
    both("let $f := fn:filter(?, function($a, $b, $c) { true() }) return count($f)", "XPTY0004");
    assert_eq!(code("let $f := fn:filter(?, function($a, $b) { true() }) return count($f)", false), "XPTY0004");
    assert_eq!(code("let $f := fn:filter(?, function($a, $b) { true() }) return count($f)", true), "1");
    both("let $f := array:get(?, xs:untypedAtomic('2')) return $f([1, 2, 3])", "2");
    // (e) a map and an array called as functions: map:get's, array:get's
    both("[10, 20, 30](xs:untypedAtomic('2'))", "20");
    both("let $a := [10, 20, 30] return $a(<p>3</p>)", "30");
    both("map { 1: 2 }(true#0)", "FOTY0013");
    both("map { '1': 2 }(<k>1</k>)", "2");
    // (g) a body's check after conversion: 4.0's xs:numeric lets a float through
    both("substring('abc', xs:float(2))", "bc");
    both("string-join(subsequence(('a', 'b', 'c'), xs:float(2), xs:float(1)))", "b");
    // (f) the compiled tier's entries convert by F&O 3.1's row, as the
    // emitted Rust calls them (no conversion between)
    let s = |t: &str| vec![I::Atomic(A::string(t))];
    let render = |r: xdm::XdmResult<Vec<I<'_>>>| match r {
        Ok(v) => v.iter().map(|i| i.string_value().unwrap()).collect::<Vec<_>>().join(" "),
        Err(e) => e.code,
    };
    assert_eq!(render(rt::fn_substring(&s("abc"), &[I::Atomic(A::Float(2.0))], None, false)), "bc");
    assert_eq!(render(rt::fn_substring(&s("abcd"), &[I::Atomic(A::UntypedAtomic("2".into()))], Some(&[I::Atomic(A::Integer(2.into()))]), false)), "bc");
    let f = rt::function_item(0, 0, None, Vec::new());
    assert_eq!(render(rt::fn_concat(&[s("a"), f.clone()])), "FOTY0013");
    assert_eq!(render(rt::fn_string_length(&[I::Atomic(A::Integer(2.into()))])), "XPTY0004");
    assert_eq!(render(rt::fn_compare(&s("a"), &f)), "FOTY0013");
    assert_eq!(render(rt::fn_error(Some(&[I::Atomic(A::UntypedAtomic("a".into()))]), None)), "XPTY0117");
    assert_eq!(render(rt::fn_avg(&[I::Atomic(A::UntypedAtomic("abc".into()))])), "FORG0001");
    assert_eq!(render(rt::fn_abs(&[I::Atomic(A::UntypedAtomic("-2".into()))])), "2");
    // under XPath 1.0 compatibility mode the 1.0 rules first: V[1], fn:number
    assert_eq!(render(rt::fn_substring(&s("abc"), &[I::Atomic(A::string("2")), I::Atomic(A::string("x"))], None, true)), "bc");
    // every row F&O declares a fn:, map:, array: or math: function by has
    // its parameters in each language that declares it (none but the
    // variadic fn:concat by its rule); none unchecked since cl plan-0234
    // (David's decision 351: array:of-members', fn:jkey's and fn:jvalue's
    // JNode parameters coerced, which in a kernel with no JNode lets only
    // the empty sequence through)
    for (id, row) in FUNCTION_TABLE.iter().enumerate() {
        let callable = ["http://www.w3.org/2005/xpath-functions", "http://www.w3.org/2005/xpath-functions/map", "http://www.w3.org/2005/xpath-functions/array", "http://www.w3.org/2005/xpath-functions/math"].contains(&row.namespace_uri);
        if !callable || row.language == FoLanguage::EngineOnly || row.max_arity.is_none() {
            continue;
        }
        for xp40 in [false, true] {
            if !xp40 && row.language == FoLanguage::Fo40Only {
                continue;
            }
            let key = signature_key(id, row.min_arity).unwrap();
            let declared_40 = FUNCTION_SIGNATURES_40.iter().any(|(k, _)| *k == key) || LEFT_OUT_SIGNATURES_40.iter().any(|(k, _)| *k == key);
            if xp40 && !declared_40 {
                continue;
            }
            let ps = params(id, xp40).unwrap_or_else(|| panic!("{key} ({}): no parameters", if xp40 { "4.0" } else { "3.1" }));
            assert_eq!(ps.len(), row.min_arity, "{key}");
        }
    }
    for (q, want) in [("fn:jkey(1)", "XPTY0004"), ("fn:jvalue(parse-xml('<a/>'))", "XPTY0004"), ("array:of-members((1, 2))", "XPTY0004"), ("count(fn:jkey(()))", "0"), ("count(fn:jvalue(()))", "0"), ("array:size(array:of-members(()))", "0"), ("parse-xml('<a/>') ! fn:jkey()", "XPTY0004")] {
        assert_eq!(code(q, true), want, "{q}");
    }
    // the identity elided: an argument already of the type handed on as it
    // is; a literal's conversion elided when the call is planned
    let v = vec![I::Atomic(A::string("x"))];
    let st = xdm_generated::function_table::SequenceType { item: xdm_generated::function_table::ItemType::Atomic("string"), occurrence: xdm_generated::function_table::Occurrence::Optional };
    assert!(coerce::is_identity(&v, &st));
    assert!(!coerce::is_identity(&[I::Atomic(A::UntypedAtomic("x".into()))], &st));
    assert!(matches!(coerce::entry_arg(xdm::entry_signature!("fn:string-length#1"), 0, &v, false), Ok(std::borrow::Cow::Borrowed(_))));
}

/// cl plan-0234: under 4.0 a map or an array on the left of `/', or the
/// context item of an axis step, is fn:jtree's JNodes (spec:fn-40#func-jtree “fn:jtree”),
/// which this kernel has not — not yet, by name; under 3.1 it is still the
/// type error it was (XPTY0019, XPTY0020). With fn:jkey and fn:jvalue given
/// bodies (decision 351) the qt4 cases that reach them through such a path
/// would otherwise fail where the port merely lacks the JNode model.
#[test]
fn a_path_over_a_map_is_not_yet_under_4_0() {
    use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40};
    let code = |r: Result<String, String>| match r {
        Ok(v) => v,
        Err(e) => e.split_whitespace().next().unwrap_or("").to_string(),
    };
    for (q, in_31) in [("map { 'a': 1 } / a", "XPTY0019"), ("[1, 2] / *", "XPTY0019"), ("map { 'a': 1 } ! child::a", "XPTY0020")] {
        assert_eq!(code(evaluate_text(q)), in_31, "3.1: {q}");
        assert_eq!(code(evaluate_text_40(q)), "NOTYET", "4.0: {q}");
    }
    assert_eq!(code(evaluate_text_40("parse-xml('<a><b/></a>') / a / b ! name()")), "b");
}
