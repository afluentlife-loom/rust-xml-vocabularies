//! cl plan-0732 (decision 1255): the errors the specification requires that
//! cl plan-0727 announced (`unrefused-CODE') and that are raised now, XSLT
//! 3.0's static errors and XTDE1490. Each code has a construct that has it and
//! the one beside it that has not. docs/usage.md's table is of these cells.
#![cfg(feature = "xslt")]

use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::xslt::transform::{run, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::rt::Item;
use xdm::Document;

struct Host;

impl Resources for Host {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        path.ends_with("/one.xsl").then(|| br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0"><xsl:variable name="s" static="yes" select="1"/></xsl:stylesheet>"#.to_vec())
    }
}

/// (the code; where it stands: a declaration, a body, a package, or a body
/// whose error is the run's; what has the error; what has not).
const CELLS: &[(&str, char, &str, &str)] = &[
    ("XTSE0010", 'B', r##"<xsl:choose><xsl:when test="1"/><xsl:otherwise/><xsl:otherwise/></xsl:choose>"##, r##"<xsl:choose><xsl:when test="1"/><xsl:otherwise/></xsl:choose>"##),
    ("XTSE0020", 'T', r##"<xsl:mode warning-on-no-match="Yes"/>"##, r##"<xsl:mode warning-on-no-match=" yes "/>"##),
    ("XTSE0080", 'T', r##"<xsl:template name="xs:t"/>"##, r##"<xsl:template name="f:t"/>"##),
    ("XTSE0085", 'B', r##"<o xsl:extension-element-prefixes="xs"/>"##, r##"<o xsl:extension-element-prefixes="f"/>"##),
    ("XTSE0090", 'B', r##"<xsl:value-of select="1" odd="2"/>"##, r##"<xsl:value-of select="1" f:odd="2"/>"##),
    ("XTSE0110", 'B', r##"<o xsl:version="three"/>"##, r##"<o xsl:version="3.0"/>"##),
    ("XTSE0120", 'T', r##"loose text"##, r##"<f:data>loose text</f:data>"##),
    ("XTSE0125", 'B', r##"<o xsl:default-collation="urn:none"/>"##, r##"<o xsl:default-collation="urn:none http://www.w3.org/2005/xpath-functions/collation/codepoint"/>"##),
    ("XTSE0260", 'T', r##"<xsl:strip-space elements="a">x</xsl:strip-space>"##, r##"<xsl:strip-space elements="a"> <!-- x --> </xsl:strip-space>"##),
    ("XTSE0270", 'T', r##"<xsl:strip-space elements="a"/><xsl:preserve-space elements="a"/>"##, r##"<xsl:strip-space elements="a"/><xsl:preserve-space elements="b f:a"/>"##),
    ("XTSE0340", 'T', r##"<xsl:template match="a | .[. = 1]"/>"##, r##"<xsl:template match="a[. | .[. = 1]] | key('k', .) | a[1]"/>"##),
    ("XTSE0500", 'T', r##"<xsl:template name="t" priority="1"/>"##, r##"<xsl:template name="t" match="a" priority="1"/>"##),
    ("XTSE0530", 'T', r##"<xsl:template match="a" priority="1e3"/>"##, r##"<xsl:template match="a" priority="-1.5"/>"##),
    ("XTSE0545", 'T', r##"<xsl:mode use-accumulators="#all"/><xsl:mode use-accumulators=""/>"##, r##"<xsl:mode on-no-match="fail"/><xsl:mode warning-on-no-match="yes"/><xsl:mode warning-on-no-match="true"/>"##),
    ("XTSE0550", 'T', r##"<xsl:template match="a" mode="m m"/>"##, r##"<xsl:template match="a" mode="m n"/>"##),
    ("XTSE0580", 'B', r##"<xsl:iterate select="1"><xsl:param name="p"/><xsl:param name="p"/></xsl:iterate>"##, r##"<xsl:iterate select="1"><xsl:param name="p"/><xsl:param name="f:p"/></xsl:iterate>"##),
    ("XTSE0680", 'T', r##"<xsl:template name="t"/><xsl:template name="u"><xsl:call-template name="t"><xsl:with-param name="q"/></xsl:call-template></xsl:template>"##, r##"<xsl:template name="t"/><xsl:template name="u"><xsl:call-template name="t"><xsl:with-param name="q" tunnel="yes"/></xsl:call-template></xsl:template>"##),
    ("XTSE0710", 'T', r##"<xsl:attribute-set name="a" use-attribute-sets="b"/>"##, r##"<xsl:attribute-set name="a" use-attribute-sets="b"/><xsl:attribute-set name="b"/>"##),
    ("XTSE0760", 'T', r##"<xsl:function name="f:a"><xsl:param name="p" select="1"/></xsl:function>"##, r##"<xsl:function name="f:a"><xsl:param name="p"/></xsl:function>"##),
    ("XTSE0805", 'B', r##"<o xsl:if="1"/>"##, r##"<o xsl:version="3.0"/>"##),
    ("XTSE0809", 'B', r##"<o xsl:exclude-result-prefixes="#default"/>"##, r##"<o xmlns="urn:o" xsl:exclude-result-prefixes="#default"/>"##),
    ("XTSE0810", 'T', r##"<xsl:namespace-alias stylesheet-prefix="f" result-prefix="xs"/><xsl:namespace-alias stylesheet-prefix="f" result-prefix="err"/>"##, r##"<xsl:namespace-alias stylesheet-prefix="f" result-prefix="xs"/><xsl:namespace-alias stylesheet-prefix="f" result-prefix="xs"/>"##),
    ("XTSE0840", 'B', r##"<o><xsl:attribute name="a" select="1">x</xsl:attribute></o>"##, r##"<o><xsl:attribute name="a" select="1"><xsl:fallback/></xsl:attribute></o>"##),
    ("XTSE0870", 'B', r##"<xsl:value-of select="1">x</xsl:value-of>"##, r##"<xsl:value-of>x</xsl:value-of>"##),
    ("XTSE0880", 'B', r##"<xsl:processing-instruction name="p" select="1">x</xsl:processing-instruction>"##, r##"<xsl:processing-instruction name="p">x</xsl:processing-instruction>"##),
    ("XTSE0910", 'B', r##"<o><xsl:namespace name="p" select="1">x</xsl:namespace></o>"##, r##"<o><xsl:namespace name="p">x</xsl:namespace></o>"##),
    ("XTSE0940", 'B', r##"<xsl:comment select="1">x</xsl:comment>"##, r##"<xsl:comment>x</xsl:comment>"##),
    ("XTSE0975", 'B', r##"<xsl:number value="1" level="any"/>"##, r##"<xsl:number value="1" format="a"/>"##),
    ("XTSE1015", 'B', r##"<xsl:perform-sort select="1"><xsl:sort select=".">x</xsl:sort></xsl:perform-sort>"##, r##"<xsl:perform-sort select="1"><xsl:sort>x</xsl:sort></xsl:perform-sort>"##),
    ("XTSE1017", 'B', r##"<xsl:perform-sort select="1"><xsl:sort/><xsl:sort stable="yes"/></xsl:perform-sort>"##, r##"<xsl:perform-sort select="1"><xsl:sort stable="yes"/><xsl:sort/></xsl:perform-sort>"##),
    ("XTSE1040", 'B', r##"<xsl:perform-sort select="1"><xsl:sort/><a/></xsl:perform-sort>"##, r##"<xsl:perform-sort><xsl:sort/><a/></xsl:perform-sort>"##),
    ("XTSE1060", 'T', r##"<xsl:template match="a[current-group()]"/>"##, r##"<xsl:template match="a[. = 'current-group()'] (: current-group() :)"/>"##),
    ("XTSE1070", 'T', r##"<xsl:template match="a[current-grouping-key()]"/>"##, r##"<xsl:template match="a[. = 'current-grouping-key()']"/>"##),
    ("XTSE1080", 'B', r##"<xsl:for-each-group select="1" group-by="." group-adjacent="."><a/></xsl:for-each-group>"##, r##"<xsl:for-each-group select="1" group-by="."><a/></xsl:for-each-group>"##),
    ("XTSE1130", 'B', r##"<xsl:analyze-string select="'a'" regex="a"><xsl:fallback/></xsl:analyze-string>"##, r##"<xsl:analyze-string select="'a'" regex="a"><xsl:matching-substring/></xsl:analyze-string>"##),
    ("XTSE1205", 'T', r##"<xsl:key name="k" match="a" use="1">x</xsl:key>"##, r##"<xsl:key name="k" match="a">x</xsl:key>"##),
    ("XTSE1210", 'T', r##"<xsl:key name="k" match="a" use="1" collation="urn:none"/>"##, r##"<xsl:key name="k" match="a" use="1" collation="http://www.w3.org/2005/xpath-functions/collation/codepoint"/>"##),
    ("XTSE1220", 'T', r##"<xsl:key name="k" match="a" use="1"/><xsl:key name="k" match="b" use="1" collation="http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive"/>"##, r##"<xsl:key name="k" match="a" use="1"/><xsl:key name="k" match="b" use="1" collation="http://www.w3.org/2005/xpath-functions/collation/codepoint"/>"##),
    ("XTSE1222", 'T', r##"<xsl:key name="k" match="a" use="1"/><xsl:key name="k" match="b" use="1" composite="yes"/>"##, r##"<xsl:key name="k" match="a" use="1"/><xsl:key name="k" match="b" use="1" composite="no"/>"##),
    ("XTSE1290", 'T', r##"<xsl:decimal-format percent="P"/><xsl:decimal-format percent="Q"/>"##, r##"<xsl:decimal-format percent="P"/><xsl:decimal-format percent="P"/>"##),
    ("XTSE1295", 'T', r##"<xsl:decimal-format zero-digit="1"/>"##, r##"<xsl:decimal-format zero-digit="&#x660;"/>"##),
    ("XTSE1300", 'T', r##"<xsl:decimal-format decimal-separator=","/>"##, r##"<xsl:decimal-format decimal-separator=","/><xsl:decimal-format grouping-separator="."/>"##),
    ("XTSE1560", 'T', r##"<xsl:output indent="no"/><xsl:output indent="yes"/>"##, r##"<xsl:output indent="no"/><xsl:output indent="false"/>"##),
    ("XTSE1580", 'T', r##"<xsl:character-map name="m"/><xsl:character-map name="m"/>"##, r##"<xsl:character-map name="m"/><xsl:character-map name="f:m"/>"##),
    ("XTSE3085", 'P', r##"<xsl:package version="3.0"><xsl:template match="a" mode="m"/></xsl:package>"##, r##"<xsl:package version="3.0" declared-modes="no"><xsl:template match="a" mode="m"/></xsl:package>"##),
    ("XTSE3088", 'T', r##"<xsl:template name="t"><xsl:context-item as="node()" use="absent"/></xsl:template>"##, r##"<xsl:template name="t"><xsl:context-item as="node()" use="optional"/></xsl:template>"##),
    ("XTSE3120", 'B', r##"<xsl:iterate select="1"><xsl:if test="1"><xsl:break/></xsl:if>x</xsl:iterate>"##, r##"<xsl:iterate select="1">x<xsl:if test="1"><xsl:break/></xsl:if></xsl:iterate>"##),
    ("XTSE3125", 'B', r##"<xsl:iterate select="1"><xsl:break select="1">x</xsl:break></xsl:iterate>"##, r##"<xsl:iterate select="1"><xsl:break>x</xsl:break></xsl:iterate>"##),
    ("XTSE3140", 'B', r##"<xsl:try select="1">x<xsl:catch/></xsl:try>"##, r##"<xsl:try>x<xsl:catch/></xsl:try>"##),
    ("XTSE3150", 'B', r##"<xsl:try select="1"><xsl:catch select="1">x</xsl:catch></xsl:try>"##, r##"<xsl:try select="1"><xsl:catch>x</xsl:catch></xsl:try>"##),
    ("XTSE3185", 'B', r##"<xsl:sequence select="1">x</xsl:sequence>"##, r##"<xsl:sequence>x</xsl:sequence>"##),
    ("XTSE3195", 'B', r##"<xsl:merge><xsl:merge-source for-each-item="1" for-each-source="'a'" select="1"><xsl:merge-key/></xsl:merge-source><xsl:merge-action/></xsl:merge>"##, r##"<xsl:merge><xsl:merge-source for-each-item="1" select="1"><xsl:merge-key/></xsl:merge-source><xsl:merge-action/></xsl:merge>"##),
    ("XTSE3200", 'B', r##"<xsl:merge><xsl:merge-source select="1"><xsl:merge-key select=".">x</xsl:merge-key></xsl:merge-source><xsl:merge-action/></xsl:merge>"##, r##"<xsl:merge><xsl:merge-source select="1"><xsl:merge-key>x</xsl:merge-key></xsl:merge-source><xsl:merge-action/></xsl:merge>"##),
    ("XTSE3280", 'B', r##"<xsl:map><xsl:map-entry key="1" select="1">x</xsl:map-entry></xsl:map>"##, r##"<xsl:map><xsl:map-entry key="1">x</xsl:map-entry></xsl:map>"##),
    ("XTSE3350", 'T', r##"<xsl:accumulator name="a" initial-value="1"><xsl:accumulator-rule match="b" select="1"/></xsl:accumulator><xsl:accumulator name="a" initial-value="1"><xsl:accumulator-rule match="b" select="1"/></xsl:accumulator>"##, r##"<xsl:accumulator name="a" initial-value="1"><xsl:accumulator-rule match="b" select="1"/></xsl:accumulator>"##),
    ("XTSE3450", 'T', r##"<xsl:import href="one.xsl"/><xsl:variable name="s" static="yes" select="2"/>"##, r##"<xsl:import href="one.xsl"/><xsl:variable name="s" static="yes" select="0 + 1"/>"##),
    ("XTDE1490", 'R', r##"<a/><xsl:result-document href=""><b/></xsl:result-document>"##, r##"<xsl:result-document href=""><b/></xsl:result-document>"##),
];

const NS: &str = r#"xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:f="urn:f" xmlns:err="http://www.w3.org/2005/xqt-errors""#;

fn sheet(kind: char, text: &str, version: &str) -> String {
    match kind {
        'P' => text.replacen("<xsl:package", &format!("<xsl:package {NS}"), 1),
        'T' => format!(r#"<xsl:stylesheet {NS} version="{version}">{text}<xsl:template match="/"><o/></xsl:template></xsl:stylesheet>"#),
        _ => format!(r#"<xsl:stylesheet {NS} version="{version}"><xsl:template match="/">{text}</xsl:template></xsl:stylesheet>"#),
    }
}

/// The error TEXT is compiled with, or run with: its code and message.
fn error(text: &str, runs: bool) -> Option<(String, String)> {
    let sheet = match compile_text(text, "file:///t/sheet.xsl", &Host) {
        Ok(s) => s,
        Err(e) => return Some((e.code.to_string(), e.message)),
    };
    assert!(!sheet.notices.iter().any(|n| n.cause.starts_with("unrefused")));
    if !runs {
        return None;
    }
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let doc: &Document = arena.alloc(Document::parse("<d/>").unwrap());
    run(&sheet, &d, Invocation { source: Some(Item::Node(doc.root_ref())), ..Invocation::default() }).err().map(|e| (e.code.to_string(), e.message))
}

#[test]
fn each_error_is_raised_and_what_stands_beside_it_is_not_one() {
    let mut wrong = Vec::new();
    for (code, kind, met, beside) in CELLS {
        let runs = *kind == 'R';
        match error(&sheet(*kind, met, "3.0"), runs) {
            Some((c, m)) if c == *code && (runs || m.contains("XSLT 3.0 \u{a7}")) => {}
            other => wrong.push(format!("{code}: {met}\n   gave {other:?}")),
        }
        if let Some(e) = error(&sheet(*kind, beside, "3.0"), runs) {
            wrong.push(format!("{code}, beside: {beside}\n   gave {e:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The message says where: the module's URI and the element's place in it.
#[test]
fn a_raised_error_names_its_section_and_its_place() {
    let (_, m) = error(&sheet('B', r#"<xsl:value-of select="1" odd="2"/>"#, "3.0"), false).unwrap();
    assert_eq!(m, "the attribute odd on xsl:value-of (XSLT 3.0 \u{a7}3.2), at file:///t/sheet.xsl#/xsl:stylesheet/xsl:template[1]/xsl:value-of[1]");
    // where the XSLT 3.0 drafts had it (cl plan-0729): the message says so
    let (c, m) = error(&sheet('B', r#"<xsl:iterate select="1"><a/><xsl:on-completion/></xsl:iterate>"#, "3.0"), false).unwrap();
    assert!(c == "XTSE0010" && m.contains("after the body (the XSLT 3.0 drafts' place)"), "{c} {m}");
}

/// Forwards-compatible processing (XSLT 3.0 \u{a7}3.10) is the specification's
/// own leniency, and the only one there is.
#[test]
fn what_a_later_version_may_define_is_no_error() {
    for body in [r#"<xsl:value-of select="1" odd="2"/>"#, r#"<xsl:choose><xsl:when test="1"/><xsl:otherwise/><xsl:otherwise/></xsl:choose>"#] {
        assert!(error(&sheet('B', body, "3.0"), false).is_some());
        assert_eq!(error(&sheet('B', body, "9.0"), false), None);
    }
}

/// A principal result written by xsl:result-document and beside it, whichever
/// comes first and however deep (XSLT 3.0 \u{a7}25.1).
#[test]
fn the_principal_result_is_one() {
    for body in [
        r#"<xsl:result-document href=""><b/></xsl:result-document><a/>"#,
        r#"<xsl:result-document href=""><b/></xsl:result-document>text"#,
        r#"<a><xsl:result-document href=""><b/></xsl:result-document></a>"#,
        r#"<a><xsl:result-document href="o.xml"><b><xsl:result-document><c/></xsl:result-document></b></xsl:result-document></a>"#,
    ] {
        assert_eq!(error(&sheet('R', body, "3.0"), true).map(|e| e.0).as_deref(), Some("XTDE1490"), "{body}");
    }
    for body in [
        r#"<xsl:result-document href="o.xml"><b><xsl:result-document><c/></xsl:result-document></b></xsl:result-document>"#,
        r#"<xsl:result-document href=""><b/></xsl:result-document><xsl:value-of select="()"/>"#,
        r#"<a/><xsl:result-document href="o.xml"><b/></xsl:result-document>"#,
    ] {
        assert_eq!(error(&sheet('R', body, "3.0"), true), None, "{body}");
    }
}

/// docs/usage.md says each of them, with the example above.
#[test]
fn the_changes_note_has_every_code() {
    let doc = include_str!("../../../docs/usage.md");
    for (code, _, met, _) in CELLS {
        assert!(doc.lines().any(|l| l.starts_with(&format!("| {code} |")) && l.contains(&met.replace('|', "\\|"))), "{code}");
    }
}
