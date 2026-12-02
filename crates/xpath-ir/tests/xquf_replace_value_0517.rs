//! cl plan-0517 (decision 849): the Selvedge slice's cells — `replace
//! value of node' read as CL's IR, XQUF 3.0's category rules, and the two
//! calls (crate::update): an updating query read once with its host's
//! external variables, evaluated over live documents to a pending update
//! list (nothing edited), then applied all or nothing (decision 795). The
//! export's rows are held to CL by xforms' ratchet run
//! (tests/xquf_replace_value_0517.rs); these pin each door alone.

use weft_xpath_ir::parse::{read, ReadOptions};
use weft_xpath_ir::pul::{xml_text, PulError, XNode};
use weft_xpath_ir::update::{LiveDocument, XQueryUpdate, TARGET_NOT_LIVE};

fn ir(text: &str) -> String {
    let (ir, _) = read(text, ReadOptions { mode: weft_xpath_ir::parse::peg::Mode::XQuery, xml11: false, v40: false, update: false }).expect("read");
    weft_xpath_ir::parse::write::Statics::default().ir(&ir).map(|j| j.to_text()).unwrap_or_else(|u| format!("untranslatable {}", u.0))
}

fn category(text: &str) -> Result<bool, String> {
    let (ir, _) = read(text, ReadOptions { mode: weft_xpath_ir::parse::peg::Mode::XQuery, xml11: false, v40: false, update: false }).map_err(|e| e.code)?;
    weft_xpath_ir::parse::categories::category(&ir).map_err(|e| e.code)
}

fn shop() -> Vec<LiveDocument> {
    vec![LiveDocument::parse("<shop><item price=\"1\">old<!--c--><?p d?></item><item price=\"5\"/></shop>", "file:///shop.xml").unwrap()]
}

fn text_of(docs: &[LiveDocument]) -> String {
    xml_text(&docs[0].tree)
}

#[test]
fn the_reader_writes_cls_ir() {
    assert_eq!(ir("replace value of node $x with 1"), r#"{"h":"xquf-replace-value","a":[{"h":"variable","a":["x"]},{"h":"integer","a":[1]}]}"#);
    assert!(ir("for $n in /a return replace value of node $n/@b with \"v\"").contains("xquf-replace-value"));
    // every other updating form read to CL's IR head (cl plan-0573: refused
    // by its name until)
    for (text, head) in [("replace node /a with 1", "xquf-replace-node"), ("insert node <a/> into /b", "xquf-insert"), ("delete node /a", "xquf-delete"), ("rename node /a as 'b'", "xquf-rename"), ("copy $c := /a modify rename node $c as 'q' return $c", "xquf-rename")] {
        assert!(ir(text).contains(&format!(r#"{{"h":"{head}""#)), "{text}: {}", ir(text));
    }
}

#[test]
fn the_category_rules() {
    assert_eq!(category("replace value of node /a with 1"), Ok(true));
    assert_eq!(category("1 + 1"), Ok(false));
    // XQUF 3.0 §7.6, §7.4, §7.1's return: an updating operand admitted
    assert_eq!(category("(replace value of node /a with 1, 2)"), Ok(true));
    assert_eq!(category("if (true()) then replace value of node /a with 1 else ()"), Ok(true));
    assert_eq!(category("for $n in /a return replace value of node $n with 1"), Ok(true));
    // XQUF 3.0 §7.10: a call's arguments of any category
    assert_eq!(category("count(replace value of node /a with 1)"), Ok(true));
    // XUST0001 where a rule prohibits one (XQUF 3.0 §7.1, §7.4, §7.13, §4.3, §4.2)
    for text in [
        "let $x := replace value of node /a with 1 return 1",
        "if (replace value of node /a with 1) then 1 else 2",
        "(replace value of node /a with 1) + 1",
        "declare variable $v := replace value of node /a with 1; 1",
        "declare function local:f() { replace value of node /a with 1 }; local:f()",
    ] {
        assert_eq!(category(text), Err("XUST0001".into()), "{text}");
    }
}

#[test]
fn two_calls_over_a_live_document() {
    let mut docs = shop();
    let before = text_of(&docs);
    let update = XQueryUpdate::replacing_value("shop/item[1]/@price").unwrap();
    let list = update.replace_value(&docs, 0, "2").unwrap();
    // the first call edits nothing, and its list is inspectable
    assert_eq!(text_of(&docs), before);
    assert_eq!(list.list.primitives.len(), 1);
    assert_eq!(list.list.primitives[0].kind, "replaceValue");
    assert_eq!(list.list.primitives[0].target.path, vec![0, 0]);
    assert_eq!(list.list.bases[0].source, Some(0));
    list.apply(&mut docs).unwrap();
    assert_eq!(text_of(&docs), "<shop><item price=\"2\">old<!--c--><?p d?></item><item price=\"5\"/></shop>");
    // a later evaluation reads the edited document
    let list = update.replace_value(&docs, 0, "3").unwrap();
    list.apply(&mut docs).unwrap();
    assert!(text_of(&docs).contains("price=\"3\""));
}

#[test]
fn a_hostile_value_is_text() {
    let mut docs = shop();
    let hostile = "it's <b>}\"{$x}</b> & ') return 1";
    XQueryUpdate::replacing_value("shop/item[2]/@price").unwrap().replace_value(&docs, 0, hostile).unwrap().apply(&mut docs).unwrap();
    let XNode::Document { children } = &docs[0].tree else { panic!() };
    let XNode::Element { children: items, .. } = &children[0] else { panic!() };
    let XNode::Element { attributes, .. } = &items[1] else { panic!() };
    let XNode::Attribute { value, .. } = &attributes[0] else { panic!() };
    assert_eq!(value, hostile);
}

#[test]
fn each_target_kind() {
    let element = XQueryUpdate::replacing_value("shop/item[1]").unwrap();
    let mut docs = shop();
    element.replace_value(&docs, 0, "new").unwrap().apply(&mut docs).unwrap();
    assert_eq!(text_of(&docs), "<shop><item price=\"1\">new</item><item price=\"5\"/></shop>");
    // replaceElementContent with no text node (XQUF 3.0 §8.1.10)
    let mut docs = shop();
    let emptied = XQueryUpdate::new("replace value of node shop/item[1] with ()", &[]).unwrap();
    let list = emptied.evaluate(&docs, Some(0), &[]).unwrap();
    assert_eq!(list.list.primitives[0].kind, "replaceElementContent");
    assert!(list.list.primitives[0].content.is_empty());
    list.apply(&mut docs).unwrap();
    assert_eq!(text_of(&docs), "<shop><item price=\"1\"/><item price=\"5\"/></shop>");
    for (location, value, after) in [("shop/item[1]/text()", "t", ">t<!--c-->"), ("shop/item[1]/comment()", "k", "<!--k-->"), ("shop/item[1]/processing-instruction()", "q", "<?p q?>")] {
        let mut docs = shop();
        XQueryUpdate::replacing_value(location).unwrap().replace_value(&docs, 0, value).unwrap().apply(&mut docs).unwrap();
        assert!(text_of(&docs).contains(after), "{location}: {}", text_of(&docs));
    }
    // XQUF 3.0 §5.3.2's dynamic errors, raised by the first call
    let docs = shop();
    let code = |location: &str, value: &str| XQueryUpdate::replacing_value(location).unwrap().replace_value(&docs, 0, value).unwrap_err().code.to_string();
    assert_eq!(code("shop/item[1]/comment()", "a--b"), "XQDY0072");
    assert_eq!(code("shop/item[1]/comment()", "a-"), "XQDY0072");
    assert_eq!(code("shop/item[1]/processing-instruction()", "?>"), "XQDY0026");
    assert_eq!(code("shop/none", "1"), "XUDY0027");
    assert_eq!(code("shop/item", "1"), "XUTY0008");
    assert_eq!(code("shop/item[1]/@price/string()", "1"), "XUTY0008");
}

#[test]
fn xudy0017_before_any_edit() {
    let mut docs = shop();
    let before = docs.clone();
    let twice = XQueryUpdate::new("(replace value of node shop/item[1]/@price with $a, replace value of node shop/item[2]/@price with $a, replace value of node shop/item[1]/@price with $b)", &["a", "b"]).unwrap();
    let list = twice.evaluate(&docs, Some(0), &[("a", "7"), ("b", "8")]).unwrap();
    assert!(matches!(list.apply(&mut docs), Err(PulError::Code("XUDY0017", _))));
    assert_eq!(docs, before);
}

#[test]
fn a_stale_base_is_refused_before_any_edit() {
    let mut docs = shop();
    let price = XQueryUpdate::replacing_value("shop/item[1]/@price").unwrap();
    let first = price.replace_value(&docs, 0, "2").unwrap();
    let second = price.replace_value(&docs, 0, "3").unwrap();
    first.apply(&mut docs).unwrap();
    let applied = docs.clone();
    // the second list was computed against the document before the first
    assert_eq!(second.apply(&mut docs), Err(PulError::Base(0)));
    assert_eq!(docs, applied);
}

#[test]
fn a_target_in_no_live_document_is_refused_by_name() {
    let docs = shop();
    let constructed = XQueryUpdate::new("replace value of node <a b='1'/>/@b with 2", &[]).unwrap();
    let e = constructed.evaluate(&docs, Some(0), &[]).unwrap_err();
    assert!(e.message.starts_with(TARGET_NOT_LIVE), "{}", e.message);
}

#[test]
fn xml_id_is_an_id_after_its_value_is_replaced() {
    let mut docs = vec![LiveDocument::parse("<a xml:id=\"x\"/>", "file:///a.xml").unwrap()];
    XQueryUpdate::replacing_value("a/@xml:id").unwrap().replace_value(&docs, 0, "y").unwrap().apply(&mut docs).unwrap();
    let XNode::Document { children } = &docs[0].tree else { panic!() };
    let XNode::Element { attributes, .. } = &children[0] else { panic!() };
    let XNode::Attribute { value, typed, .. } = &attributes[0] else { panic!() };
    assert_eq!(value, "y");
    assert!(typed.is_some_and(|t| t.is_id));
}

#[test]
fn the_api_refuses_by_name() {
    // every updating form read (cl plan-0573: refused by name until); an
    // undeclared variable
    assert!(XQueryUpdate::new("insert node <a/> into /b", &[]).is_ok());
    assert_eq!(XQueryUpdate::new("if (replace value of node /a with 1) then 1 else 2", &[]).unwrap_err().code.to_string(), "XUST0001");
    assert_eq!(XQueryUpdate::new("replace value of node /a with $v", &[]).unwrap_err().code.to_string(), "XPST0008");
    let docs = shop();
    assert!(XQueryUpdate::replacing_value("shop").unwrap().evaluate(&docs, Some(0), &[("other", "1")]).is_err());
    // outside an updating evaluation the form is refused by name
    let e = weft_xpath_ir::xquery::evaluate_text_message("(replace value of node <a/> with 1)[2]", false).unwrap_err();
    assert!(e.contains("outside an updating evaluation") || e.starts_with("NOTYET"), "{e}");
}

#[test]
fn a_catch_drops_its_try_clauses_updates() {
    // XQUF 3.0 §7.5: the try clause's pending updates are dropped when a
    // catch clause is taken
    let docs = shop();
    let update = XQueryUpdate::new("try { (replace value of node shop/item[1]/@price with 9, error()) } catch * { replace value of node shop/item[2]/@price with 8 }", &[]).unwrap();
    let list = update.evaluate(&docs, Some(0), &[]).unwrap();
    assert_eq!(list.list.primitives.len(), 1);
    assert_eq!(list.list.primitives[0].target.path, vec![0, 1]);
    assert_eq!(list.list.primitives[0].value.as_str(), Some("8"));
}
