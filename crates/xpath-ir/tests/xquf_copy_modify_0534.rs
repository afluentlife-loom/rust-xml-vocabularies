//! cl plan-0534 (decision 877; cl plan-0516 R3): copy modify and transform
//! with (XQUF 3.0 §5.6, XQUF 3.0 §5.7) — read as CL's IR, categorised,
//! evaluated with fresh parentless copies and the modify clause's own list
//! applied to them alone (crate::update::copy_modify); fn:identity (F&O
//! 4.0, decision 878). The export's rows are held to CL by xforms' ratchet
//! run (tests/xquf_copy_modify_0534.rs); these pin each door alone.

use weft_xpath_ir::parse::{read, ReadOptions};
use weft_xpath_ir::pul::xml_text;
use weft_xpath_ir::update::{LiveDocument, XQueryUpdate};
use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40, serialize_text};

fn options() -> ReadOptions {
    ReadOptions { mode: weft_xpath_ir::parse::peg::Mode::XQuery, xml11: false, v40: false, update: false }
}

fn ir(text: &str) -> String {
    let (ir, _) = read(text, options()).expect("read");
    weft_xpath_ir::parse::write::Statics::default().ir(&ir).map(|j| j.to_text()).unwrap_or_else(|u| format!("untranslatable {}", u.0))
}

fn category(text: &str) -> Result<bool, String> {
    let (ir, _) = read(text, options()).map_err(|e| e.code)?;
    weft_xpath_ir::parse::categories::category(&ir).map_err(|e| e.code)
}

fn xqueryx(text: &str) -> Result<String, String> {
    let (ir, namespaces) = read(text, options()).map_err(|e| e.code)?;
    weft_xpath_ir::parse::xqueryx::write(&ir, &namespaces).map_err(|e| e.to_string())
}

/// TEXT serialized, the module's own output (the pins' XML).
fn xml(text: &str) -> String {
    serialize_text(text).unwrap_or_else(|e| format!("error {e}")).trim_start_matches("<?xml version=\"1.0\" encoding=\"UTF-8\"?>").to_string()
}

#[test]
fn the_reader_writes_cls_ir() {
    let c = ir("copy $c := <a/> modify () return $c");
    assert!(c.starts_with(r#"{"h":"flwor","a":[{"h":"let","a":["c",{"h":"=","a":[]},{"h":"xquf-copy""#), "{c}");
    assert!(c.ends_with(r#"{"h":"return","a":[{"h":"xquf-modify","a":[[{"h":"variable","a":["c"]}],{"h":"sequence","a":[]},{"h":"variable","a":["c"]}]}]}]}"#), "{c}");
    // transform with: one copy of a variable no query can write, its modify
    // the focus over U, `{ }' the empty expression (TRANSFORM-WITH-IR)
    let t = ir("<a/> transform with { replace value of node b with 1 }");
    assert!(t.contains("%xquf-transform") && t.contains(r#"{"h":"xquf-focus""#), "{t}");
    assert!(!ir("<a/> transform with { }").contains("xquf-focus"));
    // the 4.0 grammar's TransformWithExpr alike
    let (four, _) = read("<a/> transform with { }", ReadOptions { v40: true, ..options() }).expect("read in 4.0");
    let (three, _) = read("<a/> transform with { }", options()).unwrap();
    assert_eq!(four, three);
    // the forms a copy modify holds are read as anywhere (cl plan-0573: a
    // rename since, refused by its name until)
    assert!(ir("copy $c := <a/> modify rename node $c as 'q' return $c").contains(r#"{"h":"xquf-rename""#));
}

#[test]
fn the_category_rules() {
    // XQUF 3.0 §5.6: the modify of either category, the return's category
    // the expression's
    assert_eq!(category("copy $c := <a/> modify replace value of node $c with 1 return $c"), Ok(false));
    assert_eq!(category("copy $c := <a/> modify () return replace value of node /x with 1"), Ok(true));
    assert_eq!(category("<a/> transform with { replace value of node . with 1 }"), Ok(false));
    // XUST0001 still where XQUF 3.0 §7 prohibits an updating operand
    assert_eq!(category("let $x := replace value of node /a with 1 return 1"), Err("XUST0001".into()));
    assert_eq!(category("copy $c := <a/> modify () return count($c) + (replace value of node /x with 1)"), Err("XUST0001".into()));
}

#[test]
fn the_return_sees_the_copys_edits_and_the_source_is_untouched() {
    assert_eq!(
        evaluate_text("let $d := document { <shop><item price='1'/></shop> } return (copy $c := $d modify replace value of node $c/shop/item/@price with 9 return string($c//@price), string($d//@price))"),
        Ok("9 1".into())
    );
    assert_eq!(xml("copy $c := <a x='1'><b>t</b></a>, $d := <e/> modify (replace value of node $c/b with 'u', replace value of node $d with 'v') return ($c, $d)"), "<a x=\"1\"><b>u</b></a><e>v</e>");
}

#[test]
fn each_kind_is_copied_parentless_with_a_new_identity() {
    // XQUF 3.0 §5.6 Step 1: `The parent property of the copy of $node is set
    // to empty'; `Each copied node receives a new node identity'
    let answer = evaluate_text("let $a := <r><a x='1'>t<!--c--><?p d?></a></r>/a return for $n in ($a, $a/@x, $a/text(), $a/comment(), $a/processing-instruction(), root($a)) return copy $c := $n modify () return (empty($c/..), $c is $n, string($c) eq string($n))");
    // six kinds, each copy parentless, not the original, of its value
    assert_eq!(answer, Ok(["true false true"; 6].join(" ")));
}

#[test]
fn xudy0014_and_xuty0013() {
    // XQUF 3.0 §5.6: a modify target the copy clause did not create
    assert_eq!(evaluate_text("let $e := <a/> return copy $c := <b/> modify replace value of node $e with 1 return $c"), Err("XUDY0014".into()));
    // `must be a single node [err:XUTY0013]'
    assert_eq!(evaluate_text("copy $c := (<a/>, <b/>) modify () return $c"), Err("XUTY0013".into()));
    assert_eq!(evaluate_text("copy $c := 1 modify () return $c"), Err("XUTY0013".into()));
}

#[test]
fn transform_with_has_the_copy_as_its_focus() {
    // XQUF 3.0 §5.7: `N transform with { U }' is `copy $v := N modify
    // $v!(U) return $v'
    assert_eq!(xml("<a><b>t</b></a> transform with { replace value of node b with 'u' }"), "<a><b>u</b></a>");
    assert_eq!(xml("<a><b>t</b></a> transform with { }"), "<a><b>t</b></a>");
    assert_eq!(evaluate_text("let $a := <a/> return ($a transform with { }) is $a"), Ok("false".into()));
}

#[test]
fn a_copy_modify_inside_an_updating_query_keeps_its_list_apart() {
    let mut docs = vec![LiveDocument::parse("<shop><item price=\"1\"/><item price=\"5\"/></shop>", "file:///shop.xml").unwrap()];
    let update = XQueryUpdate::new("replace value of node shop/item[1]/@price with (copy $c := shop/item[2] modify replace value of node $c/@price with 7 return string($c/@price))", &[]).unwrap();
    let list = update.evaluate(&docs, Some(0), &[]).unwrap();
    assert_eq!(list.list.primitives.len(), 1, "the modify clause's primitive is not the query's");
    assert_eq!(list.list.primitives[0].value.as_str(), Some("7"));
    list.apply(&mut docs).unwrap();
    assert_eq!(xml_text(&docs[0].tree), "<shop><item price=\"7\"/><item price=\"5\"/></shop>");
}

#[test]
fn a_try_takes_its_targets_xudy0017() {
    // XQUF 3.0 §7.5: the try target's list `is checked for compatibility
    // using upd:compatibilityCheck' — inside the try, so its catch takes it
    assert_eq!(
        evaluate_text("copy $c := <a/> modify (try { (replace value of node $c with 1, replace value of node $c with 2) } catch err:XUDY0017 { replace value of node $c with 3 }) return string($c)"),
        Ok("3".into())
    );
    // without the try, the apply raises it
    assert_eq!(evaluate_text("copy $c := <a/> modify (replace value of node $c with 1, replace value of node $c with 2) return $c"), Err("XUDY0017".into()));
}

#[test]
fn the_xqueryx_of_each_form() {
    let c = xqueryx("copy $c := <a/> modify replace value of node $c with 1 return $c").unwrap();
    assert!(c.contains("<xqxuf:copyModifyExpr") && c.contains("<xqxuf:transformCopies><xqxuf:transformCopy><xqx:varRef><xqx:name>c</xqx:name></xqx:varRef><xqxuf:copySource>") && c.contains("<xqxuf:modifyExpr><xqxuf:replaceExpr>") && c.contains("<xqxuf:returnExpr><xqx:varRef>"), "{c}");
    let t = xqueryx("<a/> transform with { replace value of node b with 1 }").unwrap();
    assert!(t.contains("<xqxuf:transformWithExpr") && !t.contains("copyModifyExpr"), "{t}");
    // a transform with whose modify is no one update expression: refused by
    // name, as CL refuses it
    let e = xqueryx("<a/> transform with { (replace value of node b with 1, replace value of node c with 2) }").unwrap_err();
    assert!(e.starts_with("no-standard-spelling: transform with whose modify is :sequence"), "{e}");
}

#[test]
fn fn_identity_in_4_0_alone() {
    // spec:fn-40#func-identity “fn:identity”: `The function returns $input.'
    assert_eq!(evaluate_text_40("fn:identity((1, 'a', <b/>)) => count()"), Ok("3".into()));
    assert_eq!(evaluate_text_40("fn:identity(())"), Ok("".into()));
    assert_eq!(evaluate_text("fn:identity(1)"), Err("XPST0017".into()));
}

#[test]
fn a_copys_xml_id_is_an_id_in_the_lists_tree() {
    // XQUF 3.0 §5.6: `The is-id property is set to true if the qualified
    // name of the attribute node is xml:id' — a copy's tree carries no DTD,
    // so the bridge's typed tree takes it by the name (cl decision 732)
    let mut b = xdm::builder::Builder::new();
    b.start_element(xdm::tree::QName::new(None, None, "a"));
    b.attribute(xdm::tree::QName::new(Some("http://www.w3.org/XML/1998/namespace"), Some("xml"), "id"), "i");
    b.attribute(xdm::tree::QName::new(None, None, "id"), "j");
    b.end_element();
    let doc = b.finish();
    let a = doc.root_ref().children().next().expect("the element");
    let weft_xpath_ir::pul::XNode::Element { attributes, .. } = weft_xpath_ir::pul::XNode::of_node_ref(a, true) else { panic!("an element") };
    let ids: Vec<bool> = attributes.iter().map(|x| matches!(x, weft_xpath_ir::pul::XNode::Attribute { typed: Some(t), .. } if t.is_id)).collect();
    // sorted by URI then local name: id (no namespace), then xml:id
    assert_eq!(ids, vec![false, true]);
}
