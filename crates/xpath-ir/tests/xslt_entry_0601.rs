//! cl plan-0601 (decision 1014): the run-time compiler's two front-end
//! repairs the widened XSLT oracle found, held by cells (behind `xslt', in
//! every tier since cl plan-0601: tools/green.sh's `--features xslt' set).
//!
//! R3, THE DEFAULT ENTRY (XSLT 3.0 §2.3.4): a transformation invoked with
//! nothing to process — no source, no initial match selection, no initial
//! mode and no initial template — is call-template of xsl:initial-template
//! where the stylesheet declares it, else XTDE0040; with an initial mode
//! named and nothing to process, XTDE0044 (the CL engine's
//! %IMPLICIT-INITIAL-TEMPLATE and CHECK-SOMETHING-TO-PROCESS). Until cl
//! plan-0601 the first two raised XTDE0044.
//!
//! R6, A STATIC PARAMETER'S TYPE (XSLT 3.0 §9.5): compile_text_with's values
//! reach use-when as the values they are. Until cl plan-0601 each crossed to
//! the compiler's stack as its string, so `false()' arrived as "false",
//! whose effective boolean value is true (XSLT30TS xml-to-json-B001).
#![cfg(feature = "xslt")]

use xdm::arena::TreeArena;
use xdm::{AtomicValue, XdmError};
use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::xslt::compile::compile_text_with;
use weft_xpath_ir::xslt::transform::{run, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};

struct None_;
impl Resources for None_ {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

const XSL: &str = "http://www.w3.org/1999/XSL/Transform";

/// SHEET's body inside a 3.0 stylesheet.
fn sheet(body: &str) -> String {
    format!(r#"<xsl:stylesheet xmlns:xsl="{XSL}" xmlns:xs="http://www.w3.org/2001/XMLSchema" exclude-result-prefixes="xs" version="3.0">{body}</xsl:stylesheet>"#)
}

/// TEXT run with INV, its principal result serialized, or its error code.
fn result(text: &str, statics: &[(String, Vec<AtomicValue>)], inv: Invocation<'_>) -> Result<String, String> {
    let s = compile_text_with(text, "file:///cell.xsl", &None_, statics).map_err(|e: XdmError| e.code)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let out = run(&s, &d, inv).map_err(|e| e.code)?;
    let doc = out.tree.expect("a tree");
    weft_xpath_ir::serfn::serialize_document_checked(&doc, &out.params).map_err(|e| e.code)
}

#[test]
fn nothing_to_process_calls_xsl_initial_template() {
    let text = sheet(r#"<xsl:template name="xsl:initial-template"><out>entry</out></xsl:template><xsl:template match="/"><out>matched</out></xsl:template>"#);
    let got = result(&text, &[], Invocation::default()).expect("the default entry");
    assert!(got.ends_with("<out>entry</out>"), "{got}");
}

#[test]
fn nothing_to_process_and_no_initial_template_is_xtde0040() {
    let text = sheet(r#"<xsl:template match="/"><out>matched</out></xsl:template>"#);
    assert_eq!(result(&text, &[], Invocation::default()), Err("XTDE0040".to_string()));
}

#[test]
fn a_named_mode_with_nothing_to_process_is_xtde0044() {
    let text = sheet(r#"<xsl:mode name="m"/><xsl:template name="xsl:initial-template"><out>entry</out></xsl:template><xsl:template match="/" mode="m"><out>matched</out></xsl:template>"#);
    let inv = Invocation { mode: Some("m".to_string()), ..Invocation::default() };
    assert_eq!(result(&text, &[], inv), Err("XTDE0044".to_string()));
}

#[test]
fn a_named_template_is_still_the_entry() {
    let text = sheet(r#"<xsl:template name="xsl:initial-template"><out>entry</out></xsl:template><xsl:template name="t"><out>t</out></xsl:template>"#);
    let inv = Invocation { template: Some("t".to_string()), ..Invocation::default() };
    assert!(result(&text, &[], inv).expect("t").ends_with("<out>t</out>"));
}

#[test]
fn a_static_boolean_keeps_its_type() {
    let text = sheet(r#"<xsl:param name="p" as="xs:boolean" select="true()" static="yes"/><xsl:template name="xsl:initial-template"><out><xsl:value-of select="'on'" use-when="$p"/><xsl:value-of select="'off'" use-when="not($p)"/></out></xsl:template>"#);
    let off = vec![("p".to_string(), vec![AtomicValue::Boolean(false)])];
    assert!(result(&text, &off, Invocation::default()).expect("false()").ends_with("<out>off</out>"));
    let on = vec![("p".to_string(), vec![AtomicValue::Boolean(true)])];
    assert!(result(&text, &on, Invocation::default()).expect("true()").ends_with("<out>on</out>"));
}

#[test]
fn a_static_integer_compares_as_a_number() {
    let text = sheet(r#"<xsl:param name="n" as="xs:integer" select="1" static="yes"/><xsl:template name="xsl:initial-template"><out><xsl:value-of select="'big'" use-when="$n gt 9"/></out></xsl:template>"#);
    let ten = vec![("n".to_string(), vec![AtomicValue::Integer(10.into())])];
    assert!(result(&text, &ten, Invocation::default()).expect("10").ends_with("<out>big</out>"));
    // a text that needs no parameter still compiles by compile_text
    assert!(compile_text(&sheet(""), "file:///cell.xsl", &None_).is_ok());
}
