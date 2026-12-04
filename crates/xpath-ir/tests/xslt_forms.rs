//! plan-0039 S3: the runtime XSLT compiler's pins — stylesheets small
//! enough to read, each answer the CL engine's (the XSLT run, examples/
//! xslt.rs, holds the compiler to the engine over the W3C suite; these need
//! no export and run in tools/green.sh).
#![cfg(feature = "xslt")]

use weft_xpath_ir::xslt::transform::transform_text;

const DECL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

fn sheet(body: &str) -> String {
    format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" exclude-result-prefixes="xs">{body}</xsl:stylesheet>"#)
}

fn run(body: &str, source: &str) -> Result<String, String> {
    transform_text(&sheet(body), Some(source), None)
}

// A literal result element copies every namespace in scope on it in the
// stylesheet but the XSLT namespace and the excluded ones (XSLT 3.0 §11.1.3): xmlns:f
// and xmlns:err below travel.

#[test]
fn template_rules_and_value_of() {
    let s = r#"<xsl:template match="/"><out><xsl:apply-templates select="//b"/></out></xsl:template>
               <xsl:template match="b"><x n="{position()}"><xsl:value-of select="."/></x></xsl:template>"#;
    assert_eq!(run(s, "<a><b>1</b><c><b>2</b></c></a>").unwrap(), format!(r#"{DECL}<out><x n="1">1</x><x n="2">2</x></out>"#));
}

#[test]
fn the_built_in_rules_copy_text() {
    assert_eq!(run("", "<a>x<b>y</b></a>").unwrap(), format!("{DECL}xy"));
}

#[test]
fn variables_for_each_and_sort() {
    let s = r#"<xsl:template match="/"><xsl:variable name="n" select="count(//i)"/>
               <out total="{$n}"><xsl:for-each select="//i"><xsl:sort select="." data-type="number" order="descending"/><xsl:value-of select="."/><xsl:text>,</xsl:text></xsl:for-each></out></xsl:template>"#;
    assert_eq!(run(s, "<r><i>2</i><i>10</i><i>1</i></r>").unwrap(), format!(r#"{DECL}<out total="3">10,2,1,</out>"#));
}

#[test]
fn priorities_and_next_match() {
    let s = r#"<xsl:template match="/"><out><xsl:apply-templates select="//e"/></out></xsl:template>
               <xsl:template match="*"><any/></xsl:template>
               <xsl:template match="e[@k]"><k/><xsl:next-match/></xsl:template>
               <xsl:template match="e"><e/></xsl:template>"#;
    assert_eq!(run(s, r#"<r><e k="1"/><e/></r>"#).unwrap(), format!("{DECL}<out><k/><e/><e/></out>"));
}

#[test]
fn named_templates_params_and_tunnels() {
    let s = r#"<xsl:template match="/"><out><xsl:call-template name="t"><xsl:with-param name="p" select="2"/><xsl:with-param name="q" select="'Q'" tunnel="yes"/></xsl:call-template></out></xsl:template>
               <xsl:template name="t"><xsl:param name="p" as="xs:integer"/><xsl:value-of select="$p * 3"/><xsl:call-template name="u"/></xsl:template>
               <xsl:template name="u"><xsl:param name="q" tunnel="yes"/><xsl:value-of select="$q"/></xsl:template>"#;
    assert_eq!(run(s, "<r/>").unwrap(), format!("{DECL}<out>6Q</out>"));
}

#[test]
fn functions_keys_and_grouping() {
    let s = r#"<xsl:key name="k" match="i" use="@g"/>
               <xsl:function name="f:twice" xmlns:f="urn:f"><xsl:param name="x"/><xsl:sequence select="$x * 2"/></xsl:function>
               <xsl:template match="/" xmlns:f="urn:f"><out><xsl:value-of select="f:twice(21)"/>;<xsl:value-of select="count(key('k', 'a'))"/>;<xsl:for-each-group select="//i" group-by="@g"><xsl:value-of select="current-grouping-key(), count(current-group())" separator=":"/>|</xsl:for-each-group></out></xsl:template>"#;
    assert_eq!(run(s, r#"<r><i g="a"/><i g="b"/><i g="a"/></r>"#).unwrap(), format!(r#"{DECL}<out xmlns:f="urn:f">42;2;a:2|b:1|</out>"#));
}

#[test]
fn numbering_and_output() {
    let s = r#"<xsl:output method="text"/><xsl:template match="i"><xsl:number format="(a)"/></xsl:template>"#;
    assert_eq!(run(s, "<r><i/><i/><i/></r>").unwrap(), "(a)(b)(c)");
}

#[test]
fn an_initial_template_with_no_source() {
    let s = sheet(r#"<xsl:template name="xsl:initial-template"><out><xsl:sequence select="1 to 3"/></out></xsl:template>"#);
    assert_eq!(transform_text(&s, None, Some("Q{http://www.w3.org/1999/XSL/Transform}initial-template")).unwrap(), format!("{DECL}<out>1 2 3</out>"));
}

#[test]
fn static_errors_are_raised_at_compile_time() {
    assert_eq!(run(r#"<xsl:template match="a/.."/>"#, "<r/>").unwrap_err(), "XTSE0340");
    assert_eq!(run(r#"<xsl:template match="/"><xsl:call-template name="none"/></xsl:template>"#, "<r/>").unwrap_err(), "XTSE0650");
    assert_eq!(run(r#"<xsl:template match="/"><xsl:value-of select="1 +"/></xsl:template>"#, "<r/>").unwrap_err(), "XPST0003");
}

#[test]
fn try_catch_and_iterate() {
    let s = r#"<xsl:template match="/"><out><xsl:try><xsl:sequence select="error(xs:QName('err:FOER0000'))"/><xsl:catch errors="err:FOER0000" xmlns:err="http://www.w3.org/2005/xqt-errors"><c/></xsl:catch></xsl:try>
               <xsl:iterate select="1 to 5"><xsl:param name="sum" select="0"/><xsl:on-completion><s><xsl:value-of select="$sum"/></s></xsl:on-completion><xsl:choose><xsl:when test=". = 4"><xsl:break><b><xsl:value-of select="$sum"/></b></xsl:break></xsl:when><xsl:otherwise><xsl:next-iteration><xsl:with-param name="sum" select="$sum + ."/></xsl:next-iteration></xsl:otherwise></xsl:choose></xsl:iterate></out></xsl:template>"#;
    assert_eq!(run(s, "<r/>").unwrap(), format!(r#"{DECL}<out><c xmlns:err="http://www.w3.org/2005/xqt-errors"/><b>6</b></out>"#));
    // an xsl:break with anything after its xsl:if is in no tail position
    // (XSLT 3.0 §7.2)
    let s = s.replace("<xsl:choose><xsl:when", "<xsl:if").replace("</xsl:when><xsl:otherwise>", "</xsl:if>").replace("</xsl:otherwise></xsl:choose>", "");
    assert_eq!(run(&s, "<r/>"), Err("XTSE3120".to_string()));
}
