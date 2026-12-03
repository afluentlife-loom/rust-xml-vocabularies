//! cl plan-0688 (decision 1176): route A is a basic XSLT processor. XSLT 3.0
//! §27.1 Basic XSLT Processor: `A basic XSLT processor is an XSLT processor
//! that implements all the mandatory requirements of this specification with
//! the exception of constructs explicitly associated with an optional
//! feature'; XSLT 3.0 §27.2 Schema-Awareness Conformance Feature names what
//! such a processor does with the schema-aware feature's constructs. These
//! cells are every form XSLT 3.0 §27.2's two static rules name that cl
//! plan-0715's cells (tests/not_schema_aware_0715.rs) leave out, the forms
//! the rules leave alone, and the data model XSLT 3.0 §27.2 constrains.
#![cfg(feature = "xslt")]

use weft_xpath_ir::xslt::transform::transform_text;
use weft_xpath_ir::xslt::{compile_text, Resources};

/// BODY in a 3.0 stylesheet.
fn sheet(body: &str) -> String {
    format!(r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:f="urn:f" exclude-result-prefixes="xs f" version="3.0">{body}</xsl:stylesheet>"#)
}

/// DECLS beside an initial template T whose body is BODY, run with no
/// source: the result after the declaration, or the code.
fn run(decls: &str, body: &str) -> Result<String, String> {
    transform_text(&sheet(&format!(r#"{decls}<xsl:template name="t">{body}</xsl:template>"#)), None, Some("t")).map(|r| r.split("?>").last().unwrap_or("").to_string())
}

/// XSLT 3.0 §27.2, XTSE1660: `an as attribute whose value is a SequenceType
/// that can only match nodes with a type annotation other than xs:untyped or
/// xs:untypedAtomic' — on every instruction and declaration an `as' is
/// written on; and the [xsl:]type and [xsl:]validation forms on the
/// instructions and spellings cl plan-0715's cells do not write.
const REFUSED_1660: &[(&str, &str)] = &[
    (r#"<xsl:template name="p"><xsl:param name="x" as="element(*, xs:integer)?"/></xsl:template>"#, ""),
    (r#"<xsl:template name="p" as="element(*, xs:integer)*"/>"#, ""),
    (r#"<xsl:function name="f:f" as="element(*, xs:integer)?"><xsl:sequence select="()"/></xsl:function>"#, ""),
    (r#"<xsl:function name="f:f"><xsl:param name="x" as="attribute(*, xs:string)"/></xsl:function>"#, ""),
    (r#"<xsl:global-context-item as="document-node(element(*, xs:integer))" use="optional"/>"#, ""),
    (r#"<xsl:template match="a"><xsl:context-item as="element(*, xs:integer)"/></xsl:template>"#, ""),
    (r#"<xsl:accumulator name="acc" as="element(*, xs:integer)?" initial-value="()"><xsl:accumulator-rule match="a" select="()"/></xsl:accumulator>"#, ""),
    (r#"<xsl:variable name="g" as="element(*,xs:integer)+" select="()"/>"#, ""),
    (r#"<xsl:variable name="g" as="element( a , xs:date )" select="()"/>"#, ""),
    (r#"<xsl:attribute-set name="s"><xsl:attribute name="a" type="xs:integer" select="1"/></xsl:attribute-set>"#, ""),
    ("", r#"<xsl:element name="e" _type="{'xs:' || 'integer'}"/>"#),
    ("", r#"<xsl:element name="e" validation=" strict "/>"#),
    ("", r#"<xsl:merge><xsl:merge-source select="()" type="xs:untyped"><xsl:merge-key select="."/></xsl:merge-source><xsl:merge-action/></xsl:merge>"#),
    ("", r#"<xsl:merge><xsl:merge-source select="()" validation="strict"><xsl:merge-key select="."/></xsl:merge-source><xsl:merge-action/></xsl:merge>"#),
    ("", r#"<xsl:source-document href="x" type="xs:untyped"/>"#),
    ("", r#"<xsl:result-document href="x" type="xs:untyped"><a/></xsl:result-document>"#),
    ("", r#"<xsl:document type="xs:untyped"><a/></xsl:document>"#),
    ("", r#"<xsl:copy-of select="/" type="xs:integer"/>"#),
    ("", r#"<xsl:copy select="/" validation="strict"/>"#),
    ("", r#"<xsl:attribute name="a" validation="strict" select="1"/>"#),
    (r#"<xsl:function name="f:g"><out xsl:type="xs:integer"/></xsl:function>"#, r#"<xsl:sequence select="f:g()"/>"#),
];

#[test]
fn what_the_rule_names_is_refused() {
    for (decls, body) in REFUSED_1660 {
        assert_eq!(run(decls, body), Err("XTSE1660".to_string()), "{decls}{body}");
    }
}

/// An `as' that a node of an untyped tree can match asks nothing: xs:anyType
/// and xs:untyped for an element, xs:anyAtomicType, xs:anySimpleType and
/// xs:untypedAtomic for an attribute (XSLT 3.0 §27.2: `Element nodes must be
/// annotated with the type annotation xs:untyped, and attribute nodes with
/// the type annotation xs:untypedAtomic').
#[test]
fn what_an_untyped_tree_matches_runs() {
    for t in ["element(*, xs:anyType)", "element(a, xs:untyped)?", "attribute(*, xs:anyAtomicType)", "attribute(*, xs:anySimpleType)", "attribute(b, xs:untypedAtomic)"] {
        let made = if t.starts_with("element") { r#"<a b="1"/>"# } else { r#"<xsl:attribute name="b" select="1"/>"# };
        assert_eq!(run("", &format!(r#"<xsl:variable name="v" as="{t}">{made}</xsl:variable><out><xsl:sequence select="$v"/></out>"#)), Ok(if t.starts_with("element") { r#"<out><a b="1"/></out>"# } else { r#"<out b="1"/>"# }.to_string()), "{t}");
    }
}

/// What the rule leaves to XPath: `A processor that rejects an
/// xsl:import-schema declaration will also reject any reference to a
/// user-defined type defined in a schema, or to a user-defined element or
/// attribute declaration' (XSLT 3.0 §27.2's Note) — with XPath 3.1's
/// XPST0008, a name not in the static context, not with XTSE1660.
#[test]
fn a_declaration_no_schema_made_is_xpath_s() {
    for t in ["schema-element(a)", "schema-attribute(b)*"] {
        assert_eq!(run(&format!(r#"<xsl:variable name="g" as="{t}" select="()"/>"#), ""), Err("XPST0008".to_string()), "{t}");
    }
}

/// XSLT 3.0 §27.2's data model: an element of a source is annotated
/// xs:untyped and an attribute xs:untypedAtomic, whatever xsi:type it
/// carries — so XTDE1665, the constraint's dynamic error, has nothing to
/// meet in this processor.
#[test]
fn a_source_is_untyped() {
    let s = sheet(r#"<xsl:template match="/"><out><xsl:value-of select="a instance of element(*, xs:untyped), a/@n instance of attribute(*, xs:untypedAtomic), data(a) instance of xs:untypedAtomic"/></out></xsl:template>"#);
    let got = transform_text(&s, Some(r#"<a xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:xs="http://www.w3.org/2001/XMLSchema" xsi:type="xs:integer" n="2">1</a>"#), None);
    assert!(got.as_deref().is_ok_and(|r| r.ends_with("<out>true true true</out>")), "{got:?}");
}

/// The book of refusals (docs/xslt-refusals.tsv): cl plan-0666's 54 P2 rows
/// that import a schema, each at XTSE1650 against a schema-aware oracle's
/// own code, each with its reason, none of them in the book of codes; and
/// the fifty-fifth, type-0164 (`3 cast as xs:anyType', no schema), left in
/// the book of codes at the code its catalog also accepts.
#[test]
fn the_refusals_are_booked() {
    let rows = |path: &str| {
        let text = xdm::host::read_text(format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_else(|e| panic!("{path}: {e}"));
        text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(|l| l.split('\t').map(str::to_string).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    let refusals = rows("docs/xslt-refusals.tsv");
    let codes = rows("docs/xslt-err-codes.tsv");
    assert_eq!(refusals.len(), 54);
    assert_eq!((refusals.iter().filter(|r| r[0] == "cl").count(), refusals.iter().filter(|r| r[0] == "swift").count()), (47, 7));
    for r in &refusals {
        assert!(r.len() == 6 && r[3] == "XTSE1650" && r[4] != "XTSE1650" && r[4] != "(none)" && r[5].contains("XTSE1650"), "{r:?}");
        assert!(!codes.iter().any(|c| c[..3] == r[..3]), "{r:?} is in the book of codes too");
    }
    assert!(codes.iter().any(|c| c[..] == ["cl", "type", "type-0164", "XPST0051", "XQST0052"]));
}

/// XTSE1650 and XTSE1660 in a package that holds both: the first the
/// compiler reaches, xsl:import-schema's (XSLT 3.0 §2.14: `It is
/// implementation-dependent which of the several errors is signaled'); every
/// one of the 54 booked rows of docs/xslt-refusals.tsv is such a package.
/// And xsl:mode typed= and xsl:import-schema in an imported module.
#[test]
fn both_rules_and_a_module() {
    assert_eq!(run(r#"<xsl:import-schema namespace="urn:x"/><xsl:mode typed="strict"/>"#, r#"<out xsl:validation="strict"/>"#), Err("XTSE1650".to_string()));
    struct One(String);
    impl Resources for One {
        fn read(&self, uri: &str) -> Option<Vec<u8>> {
            uri.ends_with("/m.xsl").then(|| self.0.clone().into_bytes())
        }
    }
    for (code, module) in [("XTSE1660", sheet(r#"<xsl:mode name="m" typed="yes"/>"#)), ("XTSE1660", sheet(r#"<xsl:function name="f:h" as="element(*, xs:date)"><xsl:sequence select="()"/></xsl:function>"#)), ("XTSE1650", sheet(r#"<xsl:import-schema schema-location="s.xsd"/>"#))] {
        let got = compile_text(&sheet(r#"<xsl:import href="m.xsl"/>"#), "file:///p.xsl", &One(module)).map(|_| ()).map_err(|e| e.code);
        assert_eq!(got, Err(code.to_string()));
    }
}
