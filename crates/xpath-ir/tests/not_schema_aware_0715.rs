//! cl plan-0715 (decision 1223): the run-time XSLT compiler is a
//! non-schema-aware processor and says so. XSLT 3.0 §27.2 Schema-Awareness
//! Conformance Feature: `Such a processor must handle constructs associated
//! with schema-aware processing as described in this section'. Until cl
//! plan-0715 system-property('xsl:is-schema-aware') answered `yes' and every
//! form below was accepted and did nothing.
#![cfg(feature = "xslt")]

use weft_xpath_ir::xslt::transform::transform_text;
use weft_xpath_ir::xslt::{compile_text, Resources};

/// BODY in a 3.0 stylesheet whose root also has ROOT's attributes.
fn sheet(root: &str, body: &str) -> String {
    format!(r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" exclude-result-prefixes="xs" version="3.0" {root}>{body}</xsl:stylesheet>"#)
}

/// BODY as the initial template's, run with no source: the result, or the code.
fn made(body: &str) -> Result<String, String> {
    transform_text(&sheet("", &format!(r#"<xsl:template name="t">{body}</xsl:template>"#)), None, Some("t")).map(|r| r.split("?>").last().unwrap_or("").to_string())
}

/// What a stylesheet can ask that only a schema-aware processor does.
const ASKS: &[(&str, &str)] = &[
    ("XTSE1660", r#"<out xsl:type="xs:untyped"/>"#),
    ("XTSE1660", r#"<out xsl:validation="strict"/>"#),
    ("XTSE1660", r#"<out xsl:default-validation="strict"/>"#),
    ("XTSE1660", r#"<xsl:element name="e" type="xs:untyped"/>"#),
    ("XTSE1660", r#"<xsl:element name="e" validation="strict"/>"#),
    ("XTSE1660", r#"<xsl:element name="e" _validation="{'str' || 'ict'}"/>"#),
    ("XTSE1660", r#"<out><xsl:attribute name="a" type="xs:integer" select="1"/></out>"#),
    ("XTSE1660", r#"<xsl:copy-of select="/" validation="strict"/>"#),
    ("XTSE1660", r#"<xsl:copy select="/" type="xs:integer"/>"#),
    ("XTSE1660", r#"<xsl:document validation="strict"><a/></xsl:document>"#),
    ("XTSE1660", r#"<xsl:result-document href="x" validation="strict"><a/></xsl:result-document>"#),
    ("XTSE1660", r#"<xsl:source-document href="x" validation="strict"/>"#),
    ("XTSE1660", r#"<xsl:variable name="v" as="element(*, xs:integer)" select="()"/>"#),
    ("XTSE1660", r#"<xsl:variable name="v" as="attribute(a, xs:date)*" select="()"/>"#),
    ("XTSE1660", r#"<xsl:variable name="v" as="document-node(element(a, xs:date))?" select="()"/>"#),
];

#[test]
fn is_schema_aware_answers_no() {
    assert_eq!(made(r#"<a><xsl:value-of select="system-property('xsl:is-schema-aware')"/></a>"#).unwrap(), "<a>no</a>");
}

#[test]
fn import_schema_is_xtse1650() {
    let t = r#"<xsl:template name="t"><out/></xsl:template>"#;
    for d in [r#"<xsl:import-schema namespace="urn:x"/>"#, r#"<xsl:import-schema><xs:schema><xs:element name="foo"/></xs:schema></xsl:import-schema>"#] {
        assert_eq!(transform_text(&sheet("", &format!("{d}{t}")), None, Some("t")), Err("XTSE1650".into()), "{d}");
    }
}

#[test]
fn what_asks_for_validation_is_xtse1660() {
    for (code, body) in ASKS {
        assert_eq!(made(body), Err(code.to_string()), "{body}");
    }
    let t = r#"<xsl:template name="t"><out/></xsl:template>"#;
    assert_eq!(transform_text(&sheet(r#"default-validation="strict""#, t), None, Some("t")), Err("XTSE1660".into()));
    for v in ["yes", "true", "1", "strict"] {
        assert_eq!(transform_text(&sheet("", &format!(r#"<xsl:mode typed="{v}"/>{t}"#)), None, Some("t")), Err("XTSE1660".into()), "typed={v}");
    }
    // a simplified stylesheet (§3.8) is read too
    assert_eq!(transform_text(r#"<out xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xsl:version="3.0"><a xsl:validation="strict"/></out>"#, Some("<d/>"), None), Err("XTSE1660".into()));
}

/// `such a processor must treat any [xsl:]validation attribute with a value
/// of preserve or lax, or a [xsl:]default-validation attribute with a value
/// of preserve as if the value were strip'; the types a node of an untyped
/// tree has are no request for another.
#[test]
fn what_asks_nothing_runs() {
    for v in ["strip", "preserve", "lax"] {
        assert_eq!(made(&format!(r#"<out xsl:validation="{v}"><xsl:element name="e" validation="{v}"/></out>"#)).unwrap(), "<out><e/></out>", "{v}");
    }
    assert_eq!(made(r#"<xsl:variable name="v" as="element(*, xs:untyped)"><a/></xsl:variable><xsl:sequence select="$v"/>"#).unwrap(), "<a/>");
    assert_eq!(made(r#"<out type="text/css" validation="strict"/>"#).unwrap(), r#"<out type="text/css" validation="strict"/>"#);
    let t = r#"<xsl:template name="t"><out/></xsl:template>"#;
    for d in [r#"<xsl:mode typed="no"/>"#, r#"<xsl:mode typed="lax"/>"#, r#"<xsl:mode typed="unspecified"/>"#, r#"<u:data xmlns:u="urn:u"><a xsl:validation="strict"/></u:data>"#] {
        assert!(transform_text(&sheet(r#"default-validation="preserve""#, &format!("{d}{t}")), None, Some("t")).is_ok(), "{d}");
    }
}

/// The way a stylesheet is written for both kinds of processor: what
/// use-when leaves out is not refused.
#[test]
fn use_when_keeps_a_stylesheet_for_both() {
    let w = r#"use-when="system-property('xsl:is-schema-aware')='yes'""#;
    let x = r#"xsl:use-when="system-property('xsl:is-schema-aware')='yes'""#;
    let text = sheet("", &format!(r#"<xsl:import-schema {w} namespace="urn:x"/><xsl:mode {w} typed="strict"/><xsl:template name="t"><out><a {x} xsl:type="xs:integer">1</a><xsl:copy-of {w} select="1" validation="strict"/><b/></out></xsl:template>"#));
    assert!(transform_text(&text, None, Some("t")).unwrap().ends_with("<out><b/></out>"));
}

/// A module at any depth is refused as the principal one is.
#[test]
fn an_included_and_an_imported_module_are_read() {
    struct One(String);
    impl Resources for One {
        fn read(&self, uri: &str) -> Option<Vec<u8>> {
            uri.ends_with("/m.xsl").then(|| self.0.clone().into_bytes())
        }
    }
    for how in ["include", "import"] {
        for (code, module) in [
            ("XTSE1650", sheet("", r#"<xsl:import-schema namespace="urn:x"/>"#)),
            ("XTSE1660", sheet("", r#"<xsl:template name="u"><xsl:copy-of select="/" validation="strict"/></xsl:template>"#)),
            ("XTSE1660", sheet(r#"default-validation="strict""#, "")),
        ] {
            let got = compile_text(&sheet("", &format!(r#"<xsl:{how} href="m.xsl"/>"#)), "file:///p.xsl", &One(module)).map(|_| ()).map_err(|e| e.code);
            assert_eq!(got, Err(code.to_string()), "{how}");
        }
    }
}
