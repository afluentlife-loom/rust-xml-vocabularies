//! What a consumer of a streamed result is given is never taken back (cl
//! plan-0730, decision 1253; XSLT 3.0 §8.3.1 Recovery of Result Trees): the
//! text parts run_in_parts hands over are the result's text in order, and
//! what a caught xsl:try rolled back, or xsl:where-populated and xsl:on-empty
//! dropped, is in none of them; an error after some parts leaves those with
//! the host; a secondary result finished inside a caught xsl:try is kept.

use std::cell::RefCell;
use std::io::Read;
use std::rc::Rc;
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::transform::{run, run_in_parts, streams_source, strip, Invocation, Stream};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::rt::Item;
use xdm::Document;

struct Nothing;

impl Resources for Nothing {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

struct One(String);

impl DocSource for One {
    fn path_of(&self, uri: &str) -> Option<String> {
        (uri == "file:///d.xml").then(|| uri.to_string())
    }
    fn bytes(&self, _path: &str) -> Option<&[u8]> {
        Some(self.0.as_bytes())
    }
    fn open(&self, _path: &str) -> Option<Box<dyn Read>> {
        Some(Box::new(std::io::Cursor::new(self.0.clone().into_bytes())))
    }
}

fn sheet(body: &str) -> String {
    format!("<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' exclude-result-prefixes='#all'><xsl:output omit-xml-declaration='yes'/><xsl:mode streamable='yes'/>{body}</xsl:stylesheet>")
}

/// N records `<i n='K'/>`.
fn records(n: usize) -> String {
    format!("<r>{}</r>", (1..=n).map(|k| format!("<i n='{k}'/>")).collect::<String>())
}

/// BODY over DOC as a stream, in scopes of one node: each part as given, and
/// the run's error code.
fn parts(body: &str, doc: &str) -> (Vec<String>, Result<(), String>) {
    let files = One(doc.to_string());
    let s = compile_text(&sheet(body), "file:///s.xsl", &Nothing).expect("compiles");
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&files);
    d.xsl.scope_bytes.0.set(1);
    streams_source(&s, &d, None).expect("streams");
    let inv = Invocation { stream: Some(Stream { input: files.open("").unwrap(), uri: "file:///d.xml".into() }), ..Invocation::default() };
    let got = Rc::new(RefCell::new(Vec::new()));
    let to = Rc::clone(&got);
    let r = run_in_parts(&s, &d, inv, true, move |t| {
        to.borrow_mut().push(t.to_string());
        Ok(())
    });
    let r = r.map(|_| ()).map_err(|e| e.code);
    let p = got.borrow().clone();
    (p, r)
}

/// BODY over DOC as a tree: the serialized principal result and the
/// secondary results' hrefs.
fn tree(body: &str, doc: &str) -> (String, Vec<String>) {
    let s = compile_text(&sheet(body), "file:///s.xsl", &Nothing).expect("compiles");
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let t = arena.alloc(Document::parse_at(doc, "file:///d.xml").unwrap());
    let inv = Invocation { source: Some(Item::Node(strip(&s, t, &d).root_ref())), ..Invocation::default() };
    let o = run(&s, &d, inv).expect("runs");
    let text = weft_xpath_ir::serfn::serialize_document_checked(&o.tree.expect("a tree"), &o.params).unwrap();
    (text, o.secondary.iter().map(|(h, ..)| h.clone()).collect())
}

const TRY: &str = "<xsl:template match='/'><out><xsl:apply-templates select='r/i'/></out></xsl:template>\
<xsl:template match='i'><xsl:try><j><xsl:value-of select='@n'/></j><xsl:if test=\"@n mod 7 = 0\"><gone/><xsl:value-of select='xs:integer(\"x\" || @n)'/></xsl:if><xsl:catch><caught/></xsl:catch></xsl:try></xsl:template>";

#[test]
fn a_caught_try_releases_nothing_it_rolls_back() {
    let doc = records(2000);
    let (p, r) = parts(TRY, &doc);
    assert_eq!(r, Ok(()));
    assert!(p.len() > 10, "{} parts: not given in parts", p.len());
    // no part holds what the try rolled back, and the parts are the tree's text
    assert!(p.iter().all(|t| !t.contains("gone")));
    assert_eq!(p.concat(), tree(TRY, &doc).0);
}

#[test]
fn what_was_given_before_an_error_stays_given() {
    let body = "<xsl:template match='/'><out><xsl:apply-templates select='r/i'/></out></xsl:template>\
<xsl:template match='i'><j><xsl:value-of select='@n'/></j><xsl:if test='@n = 1500'><xsl:value-of select='xs:integer(\"x\" || @n)'/></xsl:if></xsl:template>";
    let (p, r) = parts(body, &records(2000));
    assert_eq!(r, Err("FORG0001".to_string()));
    let given = p.concat();
    assert!(given.starts_with("<out><j>1</j><j>2</j>"), "{}", &given[..40.min(given.len())]);
    assert!(given.contains("<j>1000</j>"), "the parts before the error were given");
}

#[test]
fn where_populated_and_on_empty_write_only_what_they_keep() {
    let body = "<xsl:template match='/'><out><xsl:apply-templates select='r/i'/></out></xsl:template>\
<xsl:template match='i'><xsl:where-populated><w><xsl:if test='@n mod 2 = 0'><xsl:value-of select='@n'/></xsl:if></w></xsl:where-populated><e><xsl:if test='@n mod 3 = 0'>3</xsl:if><xsl:on-empty><none/></xsl:on-empty></e></xsl:template>";
    let doc = records(500);
    let (p, r) = parts(body, &doc);
    assert_eq!(r, Ok(()));
    assert_eq!(p.concat(), tree(body, &doc).0);
}

#[test]
fn a_secondary_result_finished_in_a_caught_try_is_kept() {
    let body = "<xsl:template match='/'><xsl:try><xsl:result-document href='s.xml'><x/></xsl:result-document><xsl:value-of select='1 div 0'/><xsl:catch>caught</xsl:catch></xsl:try></xsl:template>";
    let (text, secondary) = tree(body, "<d/>");
    assert_eq!(text, "caught");
    assert_eq!(secondary, vec!["s.xml".to_string()]);
}
