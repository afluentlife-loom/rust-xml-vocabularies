//! cl plan-0729 (decision 1252): XT-Speedo correct and fast — the repairs the
//! re-survey of Saxonica's 130 cases found in route A, each a cell, each
//! red at the port's base 008b164 as its comment says.
//!
//! - L6, TAIL CALLS (xquery-lexer-test): a stylesheet function's call in tail
//!   position — the last instruction of an xsl:choose branch or an xsl:if
//!   body, after nothing but local variables — runs in its caller's place
//!   (crate::xqeval::TailCall), so recursion in tail position takes one level
//!   of the recursion bound. XSLT 3.0 §4.7 leaves the depth to the
//!   implementation; Saxon-HE 13.0, a black box, runs such a recursion a
//!   million deep and stops a non-tail one from 3,000 (SXLM0001). At the base:
//!   XPDY0130 at 17,156 calls deep.
//! - BACKWARDS-COMPATIBLE ARITHMETIC (xsltmark-queens, -tower): in an XSLT 1.0
//!   stylesheet each arithmetic operand is converted as XPath 3.1 §3.5 says
//!   for XPath 1.0 compatibility mode. At the base: XPTY0004.
//! - xsl:iterate's CONTENT (map-datemap3-1, -3-4): xsl:on-completion after the
//!   body, the XSLT 3.0 drafts' place, is XTSE0010 (XSLT 3.0 §7.2). At the
//!   base: accepted.
//! - DOCBOOK (docbook-tests-001, found by the re-measure): a stylesheet
//!   module's external entity read under xdm::dtd::with_file_system, whose
//!   opening now goes with the parse to the thread host::deep runs it on (at
//!   the base: FODC0016 inside XTSE0165 there); and under XSLT 1.0 behavior a
//!   call on an unavailable extension function raises XTDE1425 if evaluated
//!   (XSLT 3.0 §24.1.2), not XPST0017 at compile (at the base: XPST0017 for
//!   the dyn:evaluate a function-available() test guards).
//! - THE DRAFTS' MAP SYNTAX, declined by name (item 3): `map{ K := V }' stays
//!   XPST0003 and map:new XPST0017, their messages led by
//!   `declined:pre-recommendation-map-syntax' (XPath 3.1 §2.3.2). At the base:
//!   a bare `expecting [...]' and `no function'.
#![cfg(feature = "xslt")]

use std::collections::HashMap;
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::transform::{run, strip, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::rt::Item;

const BASE: &str = "file:///cells/";

struct Files<'a>(&'a HashMap<String, Vec<u8>>);

impl DocSource for Files<'_> {
    fn path_of(&self, uri: &str) -> Option<String> {
        uri.strip_prefix(BASE).map(str::to_string)
    }
    fn bytes(&self, path: &str) -> Option<&[u8]> {
        self.0.get(path).map(Vec::as_slice)
    }
}

impl Resources for Files<'_> {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        self.0.get(uri.strip_prefix(BASE)?).cloned()
    }
}

/// BODY (the match="/" template's) with FUNCTIONS in a stylesheet of VERSION
/// over <x/>: the text result, or the error's (code, message).
fn transform(version: &str, functions: &str, body: &str) -> Result<String, (String, String)> {
    let text = format!(
        "<xsl:stylesheet xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:xs='http://www.w3.org/2001/XMLSchema' \
         xmlns:map='http://www.w3.org/2005/xpath-functions/map' xmlns:f='urn:f' version='{version}'>\
         <xsl:output method='text'/>{functions}<xsl:template match='/'>{body}</xsl:template></xsl:stylesheet>"
    );
    let files: HashMap<String, Vec<u8>> = [("x.xml".to_string(), b"<x/>".to_vec())].into();
    let fs = Files(&files);
    let e = |e: xdm::XdmError| (e.code.to_string(), e.message.to_string());
    let sheet = compile_text(&text, &format!("{BASE}c.xsl"), &fs).map_err(e)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&fs);
    *d.xsl.sheet.borrow_mut() = Some(std::sync::Arc::clone(&sheet));
    let doc = d.document(&format!("{BASE}x.xml")).map_err(e)?.expect("<x/>");
    let source = Some(Item::Node(strip(&sheet, doc, &d).root_ref()));
    let out = run(&sheet, &d, Invocation { source, ..Invocation::default() }).map_err(e)?;
    weft_xpath_ir::serfn::serialize_document_checked(&out.tree.expect("a tree"), &out.params).map_err(e)
}

fn code(r: Result<String, (String, String)>) -> String {
    match r {
        Ok(v) => v,
        Err((c, _)) => format!("!{c}"),
    }
}

const DOWN: &str = "<xsl:function name='f:down' as='xs:integer'>
  <xsl:param name='n' as='xs:integer'/><xsl:param name='acc' as='xs:integer'/>
  <xsl:choose><xsl:when test='$n le 0'><xsl:sequence select='$acc'/></xsl:when>
    <xsl:otherwise><xsl:variable name='m' select='$n - 1'/><xsl:sequence select='f:down($m, $acc + 1)'/></xsl:otherwise></xsl:choose>
</xsl:function>";

const EVEN_ODD: &str = "<xsl:function name='f:even' as='xs:string?'><xsl:param name='n' as='xs:integer'/>
  <xsl:if test='$n ge 0'><xsl:choose><xsl:when test='$n eq 0'><xsl:sequence select='\"even\"'/></xsl:when>
    <xsl:otherwise><xsl:sequence select='f:odd($n - 1)'/></xsl:otherwise></xsl:choose></xsl:if>
</xsl:function>
<xsl:function name='f:odd' as='xs:string'><xsl:param name='n' as='xs:integer'/>
  <xsl:choose><xsl:when test='$n eq 0'><xsl:sequence select='\"odd\"'/></xsl:when>
    <xsl:otherwise><xsl:sequence select='f:even($n - 1)'/></xsl:otherwise></xsl:choose>
</xsl:function>";

const NONTAIL: &str = "<xsl:function name='f:nt' as='xs:integer'><xsl:param name='n' as='xs:integer'/>
  <xsl:choose><xsl:when test='$n le 0'><xsl:sequence select='0'/></xsl:when>
    <xsl:otherwise><xsl:sequence select='1 + f:nt($n - 1)'/></xsl:otherwise></xsl:choose>
</xsl:function>";

const TYPES: &str = "<xsl:function name='f:s' as='xs:double'><xsl:param name='n' as='xs:integer'/><xsl:sequence select='f:i($n)'/></xsl:function>
<xsl:function name='f:i' as='xs:integer'><xsl:param name='n' as='xs:integer'/><xsl:sequence select='$n * 2'/></xsl:function>
<xsl:function name='f:bad' as='xs:integer'><xsl:param name='n' as='xs:integer'/><xsl:sequence select='f:str($n)'/></xsl:function>
<xsl:function name='f:str' as='xs:string'><xsl:param name='n' as='xs:integer'/><xsl:sequence select='string($n)'/></xsl:function>";

const PREFIX: &str = "<xsl:function name='f:p' as='xs:integer*'><xsl:param name='n' as='xs:integer'/>
  <xsl:choose><xsl:when test='$n le 0'><xsl:sequence select='()'/></xsl:when>
    <xsl:otherwise><xsl:sequence select='$n'/><xsl:sequence select='f:p($n - 1)'/></xsl:otherwise></xsl:choose>
</xsl:function>";

#[test]
fn tail_calls_run_in_the_callers_place() {
    // base: XPDY0130 at 17,156 calls deep
    assert_eq!(code(transform("3.0", DOWN, "<xsl:value-of select='f:down(100000, 0)'/>")), "100000");
    assert_eq!(code(transform("3.0", DOWN, "<xsl:value-of select='f:down(1000000, 0)'/>")), "1000000");
    assert_eq!(code(transform("3.0", EVEN_ODD, "<xsl:value-of select='f:even(100001)'/>")), "odd");
    // a function item's call (crate::ctx's call_inline) loops too
    assert_eq!(code(transform("3.0", DOWN, "<xsl:value-of select='let $f := f:down#2 return $f(100000, 0)'/>")), "100000");
}

#[test]
fn tail_calls_keep_the_values_and_the_types() {
    assert_eq!(code(transform("3.0", EVEN_ODD, "<xsl:value-of select='count(f:even(-1))'/>")), "0");
    // the caller's as= applied to the callee's value: an xs:integer promoted
    assert_eq!(
        code(transform("3.0", TYPES, "<xsl:value-of select='f:s(7) instance of xs:double, f:s(7) instance of xs:integer, f:s(7)'/>")),
        "true false 14"
    );
    // …and an xs:string refused by the caller's xs:integer (XSLT 3.0 §10.3)
    assert_eq!(code(transform("3.0", TYPES, "<xsl:value-of select='f:bad(1)'/>")), "!XTTE0780");
    // after an item, no tail call: every item kept
    assert_eq!(code(transform("3.0", PREFIX, "<xsl:value-of select='f:p(5)'/>")), "5 4 3 2 1");
}

#[test]
fn out_of_tail_position_the_bound_holds() {
    assert_eq!(code(transform("3.0", NONTAIL, "<xsl:value-of select='f:nt(100000)'/>")), "!XPDY0130");
}

#[test]
fn backwards_compatible_arithmetic_converts_its_operands() {
    // base: XPTY0004 — a boolean, a string, an untypedAtomic attribute
    assert_eq!(code(transform("1.0", "", "<xsl:value-of select=\"(1 = 1) * 3 + '2' + 1\"/>")), "6");
    assert_eq!(code(transform("1.0", "", "<xsl:value-of select=\"- '4'\"/>")), "-4");
    assert_eq!(code(transform("1.0", "", "<xsl:value-of select='/x/@none + 1'/>")), "NaN");
    assert_eq!(code(transform("1.0", "", "<xsl:value-of select=\"('2', '5') * 2\"/>")), "4");
    // outside compatibility mode, XPath 3.1 §3.5's type error stands
    assert_eq!(code(transform("3.0", "", "<xsl:value-of select=\"'2' + 1\"/>")), "!XPTY0004");
}

#[test]
fn xsl_iterate_takes_on_completion_before_its_body() {
    let it = |inner: &str| format!("<xsl:iterate select='1 to 3'>{inner}</xsl:iterate>");
    let param = "<xsl:param name='s' select='0'/>";
    let done = "<xsl:on-completion><xsl:value-of select='$s'/></xsl:on-completion>";
    let next = "<xsl:next-iteration><xsl:with-param name='s' select='$s + .'/></xsl:next-iteration>";
    assert_eq!(code(transform("3.0", "", &it(&format!("{param}{done}{next}")))), "6");
    // base: accepted
    assert_eq!(code(transform("3.0", "", &it(&format!("{param}{next}{done}")))), "!XTSE0010");
    assert_eq!(code(transform("3.0", "", &it(&format!("{param}{done}{done}{next}")))), "!XTSE0010");
    // (an xsl:on-completion that reads no parameter, so that only its place is wrong)
    assert_eq!(code(transform("3.0", "", &it(&format!("<xsl:on-completion select='0'/>{param}{next}")))), "!XTSE0010");
}

#[test]
fn the_drafts_map_syntax_is_declined_by_name() {
    const LEAD: &str = "declined:pre-recommendation-map-syntax";
    let refused = |body: &str| match transform("3.0", "", body) {
        Ok(v) => format!("ok {v}"),
        Err((c, m)) => format!("{c} {}", m.contains(LEAD)),
    };
    assert_eq!(refused("<xsl:value-of select=\"map{ 'a' := 1 }('a')\"/>"), "XPST0003 true");
    assert_eq!(refused("<xsl:value-of select='map:size(map{ . := 1 })'/>"), "XPST0003 true");
    assert_eq!(refused("<xsl:value-of select='map:size(map:new(()))'/>"), "XPST0017 true");
    // the Recommendation's syntax, and `:=' in a string, are not it
    assert_eq!(refused("<xsl:value-of select=\"map{ 'a' : 1 }('a')\"/>"), "ok 1");
    assert_eq!(refused("<xsl:value-of select=\"map{ 'a' : ':=' }('a')\"/>"), "ok :=");
    assert_eq!(refused("<xsl:value-of select='1 + '/>"), "XPST0003 false");
    assert_eq!(refused("<xsl:value-of select='map:nonesuch(())'/>"), "XPST0017 false");
}

#[test]
fn an_unavailable_extension_function_under_1_0_raises_only_if_evaluated() {
    let guarded = "<xsl:choose xmlns:dyn='http://exslt.org/dynamic'><xsl:when test=\"function-available('dyn:evaluate')\"><xsl:value-of select=\"dyn:evaluate('1')\"/></xsl:when><xsl:otherwise>none</xsl:otherwise></xsl:choose>";
    // base: XPST0017
    assert_eq!(code(transform("1.0", "", guarded)), "none");
    let called = "<xsl:value-of xmlns:dyn='http://exslt.org/dynamic' select=\"dyn:evaluate('1')\"/>";
    assert_eq!(code(transform("1.0", "", called)), "!XTDE1425");
    // with XSLT 1.0 behavior off, XPath 3.0's static error
    assert_eq!(code(transform("3.0", "", called)), "!XPST0017");
    // a W3C function namespace keeps it
    assert_eq!(code(transform("1.0", "", "<xsl:value-of select='fn:nonesuch()' xmlns:fn='http://www.w3.org/2005/xpath-functions'/>")), "!XPST0017");
}

/// Files read by their file: URI.
struct Disk;

impl Resources for Disk {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        std::fs::read(uri.strip_prefix("file://")?).ok()
    }
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "a fixture written to the file system and a parse on a thread of its own: WASI preview 1 has no thread to hop to (cl plan-0234, tools/green.sh wasm)")]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a fixture written to disk: a page has no file system to write it in (cl plan-0559, tools/green.sh js)")]
fn an_imported_modules_external_entity_is_read_when_the_file_system_is_open() {
    let dir = std::env::temp_dir().join(format!("weft-0729-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    std::fs::write(dir.join("e.ent"), "<!ENTITY greeting \"hello\">").expect("the entity");
    std::fs::write(
        dir.join("m.xsl"),
        "<!DOCTYPE xsl:stylesheet [<!ENTITY % e SYSTEM \"e.ent\"> %e;]>\
         <xsl:stylesheet xmlns:xsl='http://www.w3.org/1999/XSL/Transform' version='3.0'>\
         <xsl:template name='g'>&greeting;</xsl:template></xsl:stylesheet>",
    )
    .expect("the module");
    let main = "<xsl:stylesheet xmlns:xsl='http://www.w3.org/1999/XSL/Transform' version='3.0'><xsl:import href='m.xsl'/>\
                <xsl:output method='text'/><xsl:template match='/'><xsl:call-template name='g'/></xsl:template></xsl:stylesheet>";
    let base = format!("file://{}/main.xsl", dir.display());
    let res = Disk;
    // closed: refused by name
    let closed = compile_text(main, &base, &res).map(|_| ()).map_err(|e| e.code.to_string());
    assert_eq!(closed, Err("XTSE0165".to_string()));
    // open (base: still FODC0016 inside XTSE0165, the parse on another thread)
    let sheet = xdm::dtd::with_file_system(|| compile_text(main, &base, &res)).expect("the module's entity read");
    let files: HashMap<String, Vec<u8>> = [("x.xml".to_string(), b"<x/>".to_vec())].into();
    let fs = Files(&files);
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&fs);
    *d.xsl.sheet.borrow_mut() = Some(std::sync::Arc::clone(&sheet));
    let doc = d.document(&format!("{BASE}x.xml")).expect("<x/>").expect("<x/>");
    let source = Some(Item::Node(strip(&sheet, doc, &d).root_ref()));
    let out = run(&sheet, &d, Invocation { source, ..Invocation::default() }).expect("a run");
    let text = weft_xpath_ir::serfn::serialize_document_checked(&out.tree.expect("a tree"), &out.params).expect("text");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(text, "hello");
}
