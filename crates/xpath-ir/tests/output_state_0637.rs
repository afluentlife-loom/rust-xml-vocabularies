//! cl plan-0637 (decision 1086; cl plan-0630 S1, plan-0628 R3): THE
//! CALLER'S OUTPUT STATE, held by cells (behind `xslt', in every tier).
//!
//! XSLT 3.0 §25.2 makes temporary output state the content of a variable,
//! a parameter, a function and the like — not of xsl:where-populated
//! (§8.4.1) or of xsl:on-empty and xsl:on-non-empty (XSLT 3.0 §8.4.2, §8.4.3). Until cl
//! plan-0637 route A built their content (and a whole sequence
//! constructor holding xsl:on-empty) in temporary output state, so
//! disable-output-escaping there was dropped (§26.2 ignores it only in
//! temporary output state) and xsl:result-document raised XTDE1480; now
//! in the caller's, as the CL engine builds it. Each cell's expected value
//! is CL's principal result, measured cold (cl a2052421, plan-0637 S1,
//! plan-0630's cells and its two controls w10 and w11, which stay temporary
//! inside an xsl:variable).
#![cfg(feature = "xslt")]

use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::xslt::transform::{run, strip, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::rt::Item;
use xdm::Document;

struct None_;
impl Resources for None_ {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

const FLAT: &str = r#"<table><row id="1">a</row><other id="o1"/><row id="2">b</row><row id="3">c</row><row id="4">d</row><other id="o2"/><row id="5">e</row></table>"#;
const DOE: &str = r#"<xsl:value-of select="'&lt;b/&gt;'" disable-output-escaping="yes"/>"#;
const RD: &str = r#"<xsl:result-document href="w-secondary.xml"><r/></xsl:result-document>"#;

/// The cell's root template BODY run over FLAT: its principal result
/// serialized (the xml method, no declaration) and how many secondary
/// results it wrote, or the error's code.
fn cell(body: &str) -> Result<(String, usize), String> {
    let xsl = format!("<xsl:stylesheet version=\"3.0\" xmlns:xsl=\"http://www.w3.org/1999/XSL/Transform\">\n  <xsl:output method=\"xml\" omit-xml-declaration=\"yes\"/>\n  <xsl:template match=\"/\">{body}</xsl:template>\n</xsl:stylesheet>\n");
    let sheet = compile_text(&xsl, "file:///w.xsl", &None_).map_err(|e| e.code)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let doc: &Document = arena.alloc(Document::parse_at(FLAT, "file:///flat.xml").map_err(|e| e.code)?);
    let source = Some(Item::Node(strip(&sheet, doc, &d).root_ref()));
    let out = run(&sheet, &d, Invocation { source, ..Invocation::default() }).map_err(|e| e.code)?;
    let text = weft_xpath_ir::serfn::serialize_document_checked(out.tree.as_ref().expect("a tree"), &out.params).map_err(|e| e.code)?;
    Ok((text, out.secondary.len()))
}

/// (id, the root template's body, CL's principal result or error code,
/// the secondary results route A writes — one where xsl:result-document
/// runs; CL's answer is its principal result alone)
fn cells() -> Vec<(&'static str, String, Result<&'static str, &'static str>, usize)> {
    vec![
        ("w01", format!("<out><xsl:where-populated><w>{DOE}</w></xsl:where-populated></out>"), Ok("<out><w><b/></w></out>"), 0),
        ("w02", format!("<out><x>t</x><xsl:on-non-empty>{DOE}</xsl:on-non-empty></out>"), Ok("<out><x>t</x><b/></out>"), 0),
        ("w03", format!("<out><xsl:sequence select=\"()\"/><xsl:on-empty>{DOE}</xsl:on-empty></out>"), Ok("<out><b/></out>"), 0),
        ("w04", format!("<out><xsl:where-populated><w>{RD}x</w></xsl:where-populated></out>"), Ok("<out><w>x</w></out>"), 1),
        ("w05", format!("<out><xsl:sequence select=\"()\"/><xsl:on-empty>{RD}</xsl:on-empty></out>"), Ok("<out/>"), 1),
        ("w06", "<out><xsl:where-populated><w><xsl:value-of select=\"''\" disable-output-escaping=\"yes\"/></w></xsl:where-populated></out>".to_string(), Ok("<out/>"), 0),
        ("w07", format!("<out>{DOE}<xsl:on-empty>e</xsl:on-empty></out>"), Ok("<out><b/></out>"), 0),
        ("w08", format!("<out><x>t</x><xsl:on-non-empty>{RD}</xsl:on-non-empty></out>"), Ok("<out><x>t</x></out>"), 1),
        ("w09", format!("<out><w>{DOE}</w></out>"), Ok("<out><w><b/></w></out>"), 0),
        // the controls: inside a variable, temporary output state
        ("w10", format!("<out><xsl:variable name=\"v\"><xsl:where-populated><w>{DOE}</w></xsl:where-populated></xsl:variable><xsl:copy-of select=\"$v\"/></out>"), Ok("<out><w>&lt;b/&gt;</w></out>"), 0),
        ("w11", format!("<out><xsl:variable name=\"v\"><xsl:sequence select=\"()\"/><xsl:on-empty>{RD}</xsl:on-empty></xsl:variable><xsl:copy-of select=\"$v\"/></out>"), Err("XTDE1480"), 0),
    ]
}

#[test]
fn where_populated_and_the_conditional_in_the_callers_output_state() {
    let mut wrong = Vec::new();
    for (id, body, want, secondary) in cells() {
        let got = cell(&body);
        let want = want.map(|t| (t.to_string(), secondary)).map_err(str::to_string);
        if got != want {
            wrong.push(format!("{id}: got {got:?}, CL {want:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
