//! cl plan-0573 (decision 959): the remaining forms' cells — insert at each
//! position and of attributes (XQUF 3.0 §5.1), delete (XQUF 3.0 §5.2),
//! replace node (XQUF 3.0 §5.3.1), rename (XQUF 3.0 §5.4), the updating
//! functions and invoke updating (XQUF 3.0 §2.3, XQUF 3.0 §5.5, XUDY0038:
//! XQUF 3.0 §7.11), fn:put to the host's writer (XQUF 3.0 §6.1), the
//! revalidation declaration (XQUF 3.0 §4.1) — each read as CL's IR, its
//! category judged, evaluated by the two calls (crate::update) into the
//! pending update list and applied all or nothing, its dynamic errors in
//! CL's order. The export's rows are held to CL by xforms' ratchet run
//! (tests/xquf_remaining_0573.rs); these pin each door alone.

use std::sync::{Arc, Mutex};
use weft_xpath_ir::parse::{read, ReadOptions};
use weft_xpath_ir::pul::{xml_text, PulError};
use weft_xpath_ir::update::{LiveDocument, XQueryUpdate};

fn options() -> ReadOptions {
    ReadOptions { mode: weft_xpath_ir::parse::peg::Mode::XQuery, xml11: false, v40: false, update: false }
}

fn ir(text: &str) -> String {
    let (ir, _) = read(text, options()).expect("read");
    weft_xpath_ir::parse::write::Statics::default().ir(&ir).map(|j| j.to_text()).unwrap_or_else(|u| format!("untranslatable {}", u.0))
}

fn category(text: &str) -> Result<bool, String> {
    let (ir, ns) = read(text, options()).map_err(|e| e.code)?;
    weft_xpath_ir::parse::categories::category_in(&ir, &ns).map_err(|e| e.code)
}

fn shop() -> Vec<LiveDocument> {
    vec![LiveDocument::parse("<shop><item price=\"1\">old<!--c--><?p d?></item><item price=\"5\"/></shop>", "file:///shop.xml").unwrap()]
}

/// TEXT evaluated over the shop and applied: the shop's text after, or
/// the code the evaluation or the apply raised.
fn applied(text: &str) -> Result<String, String> {
    let mut docs = shop();
    let update = XQueryUpdate::new(text, &[]).map_err(|e| e.code.to_string())?;
    let list = update.evaluate(&docs, Some(0), &[]).map_err(|e| e.code.to_string())?;
    match list.apply(&mut docs) {
        Ok(()) => Ok(xml_text(&docs[0].tree)),
        Err(PulError::Code(code, _)) => Err(code.to_string()),
        Err(e) => Err(format!("{e:?}")),
    }
}

/// A copy modify's result, the query evaluated as a plain one: its value,
/// or the code it raised.
fn value(text: &str) -> String {
    weft_xpath_ir::xquery::evaluate_text_message(text, false).unwrap_or_else(|e| e.split(' ').next().unwrap_or("").to_string())
}

#[test]
fn the_reader_writes_cls_ir() {
    // XQUF 3.0 §5.1's five positions, as INSERT-TARGET-POSITION reads them
    for (text, position) in [("into", "into"), ("as first into", "as-first"), ("as last into", "as-last"), ("before", "before"), ("after", "after")] {
        assert_eq!(ir(&format!("insert node <b/> {text} $x")), format!(r#"{{"h":"xquf-insert","a":[{{"h":"{position}","a":[]}},{{"h":"element","a":[{{"h":"name","a":[]}},{{"h":"literal","a":["b"]}},{{"h":"attrs","a":[]}},{{"h":"empty-sequence","a":[]}},{{"h":"content","a":[]}},{{"h":"empty-sequence","a":[]}}]}},{{"h":"variable","a":["x"]}}]}}"#));
    }
    assert_eq!(ir("delete nodes $x"), r#"{"h":"xquf-delete","a":[{"h":"variable","a":["x"]}]}"#);
    assert_eq!(ir("replace node $x with 1"), r#"{"h":"xquf-replace-node","a":[{"h":"variable","a":["x"]},{"h":"integer","a":[1]}]}"#);
    assert_eq!(ir("rename node $x as 'y'"), r#"{"h":"xquf-rename","a":[{"h":"variable","a":["x"]},{"h":"literal","a":["y"]}]}"#);
    assert_eq!(ir("invoke updating $f(1, 2)"), r#"{"h":"xquf-invoke-updating","a":[{"h":"variable","a":["f"]},[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]]}"#);
    // the bare keyword `updating' read as %updating (XQUF 3.0 §2.3.1), and
    // the revalidation declaration as its setter (XQUF 3.0 §4.1)
    let (bare, _) = read("declare updating function local:f() { () }; 1", options()).unwrap();
    let (annotated, _) = read("declare %updating function local:f() { () }; 1", options()).unwrap();
    assert_eq!(bare, annotated);
    let (strict, _) = read("declare revalidation strict; 1", options()).unwrap();
    assert!(format!("{strict:?}").contains("Kw(\"revalidation\"), Kw(\"strict\")"), "{strict:?}");
    assert_eq!(read("declare revalidation lax; declare revalidation skip; 1", options()).unwrap_err().code, "XUST0003");
}

#[test]
fn the_category_rules() {
    // each basic updating expression, a static call of a declared %updating
    // function and of fn:put
    for q in ["insert node <a/> into /b", "delete node /a", "replace node /a with <b/>", "rename node /a as 'b'", "invoke updating $f()", "declare %updating function local:f() { () }; local:f()", "fn:put(<a/>, 'x.xml')"] {
        assert_eq!(category(q), Ok(true), "{q}");
    }
    // a partial application is simple, returning an updating function
    assert_eq!(category("declare %updating function local:f($a) { () }; local:f(?)"), Ok(false));
    // XUST0001 where XQUF 3.0 §7 prohibits an updating operand
    assert_eq!(category("if (delete node /a) then 1 else 2"), Err("XUST0001".into()));
    assert_eq!(category("(delete node /a) + 1"), Err("XUST0001".into()));
    assert_eq!(category("declare function local:f() { delete node /a }; 1"), Err("XUST0001".into()));
    assert_eq!(category("%simple function () { delete node /a }"), Err("XUST0001".into()));
    // XUST0032 on a variable, XUST0033 for two category annotations
    assert_eq!(category("declare %updating variable $v := 1; 1"), Err("XUST0032".into()));
    assert_eq!(category("declare %updating %simple function local:f() { () }; 1"), Err("XUST0033".into()));
    // an inline function is simple whatever its body
    assert_eq!(category("function () { delete node /a }"), Ok(false));
}

#[test]
fn each_insert_position() {
    assert_eq!(applied("insert node <n/> into shop/item[2]").unwrap(), r#"<shop><item price="1">old<!--c--><?p d?></item><item price="5"><n/></item></shop>"#);
    assert_eq!(applied("insert node <n/> as first into shop/item[1]").unwrap(), r#"<shop><item price="1"><n/>old<!--c--><?p d?></item><item price="5"/></shop>"#);
    assert_eq!(applied("insert node <n/> as last into shop/item[1]").unwrap(), r#"<shop><item price="1">old<!--c--><?p d?><n/></item><item price="5"/></shop>"#);
    assert_eq!(applied("insert node <n/> before shop/item[2]").unwrap(), r#"<shop><item price="1">old<!--c--><?p d?></item><n/><item price="5"/></shop>"#);
    assert_eq!(applied("insert node <n/> after shop/item[1]").unwrap(), r#"<shop><item price="1">old<!--c--><?p d?></item><n/><item price="5"/></shop>"#);
    // attributes first, then the rest: an insertAttributes beside the insert
    assert_eq!(applied("insert nodes (attribute a { 1 }, <n/>) into shop/item[2]").unwrap(), r#"<shop><item price="1">old<!--c--><?p d?></item><item a="1" price="5"><n/></item></shop>"#);
    // a document node is its children; adjacent text merged
    assert_eq!(applied("insert nodes (document { <d/> }, 'x', 'y') into shop/item[2]").unwrap(), r#"<shop><item price="1">old<!--c--><?p d?></item><item price="5"><d/>x y</item></shop>"#);
}

#[test]
fn the_insert_errors() {
    assert_eq!(applied("insert nodes (<n/>, attribute a { 1 }) into shop"), Err("XUTY0004".into()));
    assert_eq!(applied("insert nodes (attribute a { 1 }, attribute a { 2 }) into shop"), Err("XUDY0021".into()));
    assert_eq!(applied("insert node <n/> into shop/nothing"), Err("XUDY0027".into()));
    assert_eq!(applied("insert node <n/> into shop/item"), Err("XUTY0005".into()));
    assert_eq!(applied("insert node <n/> into shop/item[1]/@price"), Err("XUTY0005".into()));
    assert_eq!(applied("insert node <n/> before shop/item[1]/@price"), Err("XUTY0006".into()));
    assert_eq!(applied("insert node <n/> after <parentless/>"), Err("XUDY0029".into()));
    assert_eq!(applied("insert node attribute a { 1 } into ."), Err("XUTY0022".into()));
    assert_eq!(applied("insert node attribute a { 1 } before shop"), Err("XUDY0030".into()));
    // the attribute's binding against the element's, and against another's
    assert_eq!(applied("insert node <shop xmlns:p='u1'>{ attribute p:a { 1 } }</shop>/@*:a into <e xmlns:p='u2'/>"), Err("XUDY0023".into()));
    assert_eq!(applied("insert nodes (<e xmlns:p='u1' p:a='1'/>/@*, <e xmlns:p='u2' p:b='1'/>/@*) into shop/item[2]"), Err("XUDY0024".into()));
}

#[test]
fn delete_replace_and_rename() {
    assert_eq!(applied("delete nodes shop/item[1]/node()").unwrap(), r#"<shop><item price="1"/><item price="5"/></shop>"#);
    // a parentless node is no primitive; a node deleted twice once
    assert_eq!(applied("(delete node <a/>, delete node shop/item[2], delete node shop/item[2])").unwrap(), r#"<shop><item price="1">old<!--c--><?p d?></item></shop>"#);
    assert_eq!(applied("delete node 1"), Err("XUTY0007".into()));
    assert_eq!(applied("replace node shop/item[1] with <new/>").unwrap(), r#"<shop><new/><item price="5"/></shop>"#);
    assert_eq!(applied("replace node shop/item[2]/@price with attribute cost { 6 }").unwrap(), r#"<shop><item price="1">old<!--c--><?p d?></item><item cost="6"/></shop>"#);
    assert_eq!(applied("replace node shop/item[2]/@price with <n/>"), Err("XUTY0011".into()));
    assert_eq!(applied("replace node shop/item[2] with attribute a { 1 }"), Err("XUTY0010".into()));
    assert_eq!(applied("replace node <parentless/> with <n/>"), Err("XUDY0009".into()));
    assert_eq!(applied("rename node shop/item[1] as 'article'").unwrap(), r#"<shop><article price="1">old<!--c--><?p d?></article><item price="5"/></shop>"#);
    assert_eq!(applied("rename node shop/item[1]/processing-instruction() as 'q'").unwrap(), r#"<shop><item price="1">old<!--c--><?q d?></item><item price="5"/></shop>"#);
    assert_eq!(applied("rename node shop/item[1]/comment() as 'q'"), Err("XUTY0012".into()));
    // the new name's binding against the element's own (XUDY0023)
    assert_eq!(value("copy $c := <x xmlns='OLD'/> modify rename node $c as QName('NEW', 'n') return $c"), "XUDY0023");
}

#[test]
fn the_compatibility_checks() {
    // upd:compatibilityCheck (XQUF 3.0 §8.2.1), before any edit
    assert_eq!(applied("(rename node shop as 'a', rename node shop as 'b')"), Err("XUDY0015".into()));
    assert_eq!(applied("(replace node shop/item[1] with <a/>, replace node shop/item[1] with <b/>)"), Err("XUDY0016".into()));
    // and a try clause's own, which its catch takes (XQUF 3.0 §7.5)
    assert_eq!(applied("try { (rename node shop as 'a', rename node shop as 'b') } catch err:XUDY0015 { rename node shop as 'caught' }").unwrap(), r#"<caught><item price="1">old<!--c--><?p d?></item><item price="5"/></caught>"#);
}

#[test]
fn updating_functions() {
    // a declared %updating function's static call adds its primitives
    assert_eq!(applied("declare %updating function local:drop($n) { delete node $n }; local:drop(shop/item[1])").unwrap(), r#"<shop><item price="5"/></shop>"#);
    // invoke updating, of a reference and of an inline %updating function
    assert_eq!(applied("declare %updating function local:drop($n) { delete node $n }; invoke updating local:drop#1(shop/item[1])").unwrap(), r#"<shop><item price="5"/></shop>"#);
    assert_eq!(applied("let $f := %updating function ($n) { delete node $n } return invoke updating $f(shop/item[2])").unwrap(), r#"<shop><item price="1">old<!--c--><?p d?></item></shop>"#);
    // XQUF 3.0 §7.11: a dynamic call of an updating function is XUDY0038,
    // of a declared one, of an inline one whose body is updating, and of a
    // partial application of one; invoke updating of one item alone
    assert_eq!(applied("declare %updating function local:drop($n) { delete node $n }; let $f := local:drop#1 return $f(shop)"), Err("XUDY0038".into()));
    assert_eq!(applied("let $f := function ($n) { delete node $n } return $f(shop)"), Err("XUDY0038".into()));
    assert_eq!(applied("declare %updating function local:d($a, $n) { delete node $n }; let $f := local:d(1, ?) return $f(shop)"), Err("XUDY0038".into()));
    assert_eq!(applied("let $f := function ($n) { 1 } return invoke updating ($f, $f)(shop)"), Err("XPTY0004".into()));
}

/// A host whose writer admits the locations ADMITTED names (a prefix), and
/// keeps what it is asked to write.
struct Writing {
    admitted: &'static str,
    written: Mutex<Vec<(String, String)>>,
}

impl xdm::host::Writer for Writing {
    fn admits(&self, location: &str) -> bool {
        location.starts_with(self.admitted)
    }

    fn write(&self, location: &str, text: &str) -> Result<(), String> {
        self.written.lock().unwrap().push((location.to_string(), text.to_string()));
        Ok(())
    }
}

struct HostWith(Arc<Writing>);

impl xdm::host::Host for HostWith {
    fn read(&self, location: &str) -> Result<Vec<u8>, String> {
        xdm::host::target_host().read(location)
    }
    fn canonical(&self, location: &str) -> Option<String> {
        xdm::host::target_host().canonical(location)
    }
    fn now(&self) -> xdm::host::Now {
        xdm::host::target_host().now()
    }
    fn elapsed(&self) -> xdm::host::Moment {
        xdm::host::target_host().elapsed()
    }
    fn var(&self, name: &str) -> Option<String> {
        xdm::host::target_host().var(name)
    }
    fn deep(&self, name: &str, bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()> {
        xdm::host::target_host().deep(name, bytes, body)
    }
    fn descent_bound(&self) -> Option<usize> {
        xdm::host::target_host().descent_bound()
    }
    fn writer(&self) -> Option<&dyn xdm::host::Writer> {
        Some(&*self.0)
    }
}

#[test]
fn fn_put_goes_to_the_hosts_writer() {
    // no writer: refused by name before anything is edited
    let mut docs = shop();
    let list = XQueryUpdate::new("(fn:put(shop, 'file:///out/shop.xml'), delete node shop/item[1])", &[]).unwrap().evaluate(&docs, Some(0), &[]).unwrap();
    assert!(matches!(list.apply(&mut docs), Err(PulError::Ungranted(_))));
    assert_eq!(xml_text(&docs[0].tree), xml_text(&shop()[0].tree), "nothing edited");
    // a writer: the node stored as the list left it, once every edit held
    let writer = Arc::new(Writing { admitted: "file:///out/", written: Mutex::new(Vec::new()) });
    xdm::host::with_host(Arc::new(HostWith(Arc::clone(&writer))), || {
        let mut docs = shop();
        let list = XQueryUpdate::new("(fn:put(shop, 'file:///out/shop.xml'), delete node shop/item[1])", &[]).unwrap().evaluate(&docs, Some(0), &[]).unwrap();
        list.apply(&mut docs).unwrap();
        // one it does not admit: FODC0016, nothing edited
        let mut docs = shop();
        let list = XQueryUpdate::new("(fn:put(shop, 'file:///elsewhere/x.xml'), delete node shop/item[1])", &[]).unwrap().evaluate(&docs, Some(0), &[]).unwrap();
        assert!(matches!(list.apply(&mut docs), Err(PulError::Code("FODC0016", _))));
        assert_eq!(xml_text(&docs[0].tree), xml_text(&shop()[0].tree));
    });
    assert_eq!(*writer.written.lock().unwrap(), vec![("file:///out/shop.xml".to_string(), r#"<shop><item price="5"/></shop>"#.to_string())]);
    // FOUP0001 for a node it does not store, XUDY0031 for one URI twice,
    // XUDY0037 in a modify clause; fn:put#2 an updating function item
    assert_eq!(applied("fn:put(shop/item[1]/@price, 'file:///out/x.xml')"), Err("FOUP0001".into()));
    xdm::host::with_host(Arc::new(HostWith(Arc::clone(&writer))), || {
        let mut docs = shop();
        let list = XQueryUpdate::new("(fn:put(shop, 'file:///out/x.xml'), fn:put(shop, 'file:///out/x.xml'))", &[]).unwrap().evaluate(&docs, Some(0), &[]).unwrap();
        assert!(matches!(list.apply(&mut docs), Err(PulError::Code("XUDY0031", _))));
    });
    assert_eq!(value("copy $c := <a/> modify fn:put($c, 'file:///out/x.xml') return $c"), "XUDY0037");
    assert_eq!(applied("let $f := fn:put#2 return $f(shop, 'file:///out/x.xml')"), Err("XUDY0038".into()));
}

#[test]
fn a_constructed_element_is_xs_any_type() {
    // XQuery 3.1 §3.9.1.1: under construction preserve (the default) a
    // constructed element is annotated xs:anyType, under strip xs:untyped —
    // what CL's lists carry for an insertion's content
    let mut docs = shop();
    let list = XQueryUpdate::new("insert node <n><m/></n> into shop", &[]).unwrap().evaluate(&docs, Some(0), &[]).unwrap();
    let content = list.list.primitives[0].content[0].encode().to_text();
    assert!(content.contains(r#""type":"Q{http://www.w3.org/2001/XMLSchema}anyType""#), "{content}");
    let strip = XQueryUpdate::new("declare construction strip; insert node <n><m/></n> into shop", &[]).unwrap().evaluate(&docs, Some(0), &[]).unwrap();
    let content = strip.list.primitives[0].content[0].encode().to_text();
    assert!(!content.contains("anyType"), "{content}");
    // a copy of a parsed element keeps its xs:untyped
    let copied = XQueryUpdate::new("insert node shop/item[2] into shop", &[]).unwrap().evaluate(&docs, Some(0), &[]).unwrap();
    assert!(!copied.list.primitives[0].content[0].encode().to_text().contains("anyType"));
    // and applied under an untyped parent, upd:setToUntyped (XQUF 3.0 §8.1.3)
    list.apply(&mut docs).unwrap();
    assert!(!weft_xpath_ir::pul::canonical_text(&docs[0].tree).contains("anyType"));
}

#[test]
fn a_strict_list_is_owed_to_cl() {
    // XQUF 3.0 §4.1: the list is made in the declared mode; the device has
    // no channel to CL, so it is refused unreceived (cl plan-0529)
    let mut docs = shop();
    let list = XQueryUpdate::new("declare revalidation strict; delete node shop/item[1]", &[]).unwrap().evaluate(&docs, Some(0), &[]).unwrap();
    assert_eq!(list.list.revalidation, "strict");
    assert!(matches!(list.apply(&mut docs), Err(PulError::NotReceived(_))));
}

#[test]
fn the_xqueryx_of_each_form() {
    let xqx = |text: &str| {
        let (ir, ns) = read(text, options()).unwrap();
        weft_xpath_ir::parse::xqueryx::write(&ir, &ns)
    };
    let body = |text: &str| {
        let x = xqx(text).unwrap();
        let start = x.find("<xqx:queryBody>").unwrap() + "<xqx:queryBody>".len();
        x[start..x.find("</xqx:queryBody>").unwrap()].to_string()
    };
    const U: &str = r#" xmlns:xqxuf="http://www.w3.org/2007/xquery-update-10""#;
    assert_eq!(body("insert node $a as first into $b"), format!("<xqxuf:insertExpr{U}><xqxuf:sourceExpr><xqx:varRef><xqx:name>a</xqx:name></xqx:varRef></xqxuf:sourceExpr><xqxuf:insertInto><xqxuf:insertAsFirst></xqxuf:insertAsFirst></xqxuf:insertInto><xqxuf:targetExpr><xqx:varRef><xqx:name>b</xqx:name></xqx:varRef></xqxuf:targetExpr></xqxuf:insertExpr>"));
    assert_eq!(body("delete node $a"), format!("<xqxuf:deleteExpr{U}><xqxuf:targetExpr><xqx:varRef><xqx:name>a</xqx:name></xqx:varRef></xqxuf:targetExpr></xqxuf:deleteExpr>"));
    assert_eq!(body("replace node $a with $b"), format!("<xqxuf:replaceExpr{U}><xqxuf:targetExpr><xqx:varRef><xqx:name>a</xqx:name></xqx:varRef></xqxuf:targetExpr><xqxuf:replacementExpr><xqx:varRef><xqx:name>b</xqx:name></xqx:varRef></xqxuf:replacementExpr></xqxuf:replaceExpr>"));
    assert_eq!(body("rename node $a as 'b'"), format!("<xqxuf:renameExpr{U}><xqxuf:targetExpr><xqx:varRef><xqx:name>a</xqx:name></xqx:varRef></xqxuf:targetExpr><xqxuf:newNameExpr><xqx:stringConstantExpr><xqx:value>b</xqx:value></xqx:stringConstantExpr></xqxuf:newNameExpr></xqxuf:renameExpr>"));
    assert_eq!(body("invoke updating local:f#1(1)"), format!(r#"<xqxuf:updatingFunctionCall{U}><xqx:functionName xqx:prefix="local">f</xqx:functionName><xqx:arguments><xqx:integerConstantExpr><xqx:value>1</xqx:value></xqx:integerConstantExpr></xqx:arguments></xqxuf:updatingFunctionCall>"#));
    // no spelling: refused by name, CL's reason word for word
    let e = xqx("invoke updating $f(1)").unwrap_err();
    assert_eq!(e.no_standard_spelling.as_deref(), Some("invoke updating over :variable, no named function reference: XQUF 3.0 Appendix E.1's updatingFunctionCall is an xqx:functionCallExpr, a function name and its arguments"));
    // the revalidation declaration, strict or lax; skip is no declaration
    assert!(xqx("declare revalidation lax; 1").unwrap().contains(&format!("<xqxuf:revalidationDecl{U}>lax</xqxuf:revalidationDecl>")));
    assert!(!xqx("declare revalidation skip; 1").unwrap().contains("prolog"));
    // a decimal's scale as written (CL's XPATH-DECIMAL)
    assert!(xqx("5.00").unwrap().contains("<xqx:value>5.00</xqx:value>"));
}

#[test]
fn a_function_test_carries_its_updating_admits_while_the_facility_is_on() {
    // XQUF 3.0 §2.3.2 (CL's ANNOTATED-FUNCTION-TEST): read with the facility
    // on, every function test is marked with what its updating function
    // assertion admits; read with it off, none is
    let on = |text: &str| {
        let (ir, _) = read(text, ReadOptions { update: true, ..options() }).unwrap();
        weft_xpath_ir::parse::write::Statics::default().ir(&ir).map(|j| j.to_text()).unwrap()
    };
    let mark = |m: &str| format!(r#"{{"h":"updating-admits","a":[]}},{{"h":"{m}","a":[]}}"#);
    assert!(on("1 instance of function(*)").contains(&mark("simple")), "{}", on("1 instance of function(*)"));
    assert!(on("1 instance of %updating function(*)").contains(&mark("both")));
    assert!(on("1 instance of %updating('required') function(*)").contains(&mark("updating")));
    assert!(on("1 instance of %updating('prohibited') function(*)").contains(&mark("simple")));
    assert!(!ir("1 instance of %updating function(*)").contains("updating-admits"));
}
