//! cl plan-0727 (decision 1247): conformance notices. Each cause has a
//! stylesheet that meets it, which gives its notice and no other, and beside
//! it one that uses the same construct and is right, which gives none. A
//! notice is at the construct's place, once a run, and changes no result;
//! strict mode has an error of this implementation's own in its place.
#![cfg(feature = "xslt")]

use std::collections::BTreeSet;
use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::serfn::serialize_document_checked;
use weft_xpath_ir::xslt::notice::{strict, Notice, ERROR_CODE, ERROR_NS};
use weft_xpath_ir::xslt::transform::{run, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::rt::Item;
use xdm::Document;

struct Host;

const DOC: &str = "<d xml:id='top'><p>1</p><p>2</p></d>";

impl Resources for Host {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        (uri == "file:///t/imported.xsl").then(|| br#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0"><xsl:variable name="s" static="yes" select="1"/></xsl:stylesheet>"#.to_vec())
    }
}

impl weft_xpath_ir::ctx::DocSource for Host {
    fn path_of(&self, uri: &str) -> Option<String> {
        uri.ends_with("/doc.xml").then(|| "/t/doc.xml".to_string())
    }
    fn bytes(&self, _: &str) -> Option<&[u8]> {
        Some(DOC.as_bytes())
    }
    fn uri_of(&self, path: &str) -> String {
        format!("file://{path}")
    }
}

static HOST: Host = Host;

/// The result text and every notice of the stylesheet TOP (its declarations)
/// over SOURCE.
fn transform(text: &str, source: &str) -> (String, Vec<Notice>) {
    let sheet = compile_text(text, "file:///t/sheet.xsl", &HOST).unwrap_or_else(|e| panic!("{} {}\n{text}", e.code, e.message));
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&HOST);
    d.xsl.evaluate_enabled.set(true);
    let doc: &Document = arena.alloc(Document::parse_at(source, "file:///t/source.xml").unwrap());
    let inv = Invocation { source: Some(Item::Node(doc.root_ref())), ..Invocation::default() };
    let out = run(&sheet, &d, inv).unwrap_or_else(|e| panic!("{} {}\n{text}", e.code, e.message));
    let tree = out.tree.clone().unwrap();
    let t = serialize_document_checked(&tree, &out.params).unwrap_or_else(|e| format!("{} {}", e.code, e.message));
    (t, sheet.noticed(&out.notices))
}

fn sheet(top: &str) -> String {
    format!(r##"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:f="urn:f" xmlns:err="http://www.w3.org/2005/xqt-errors" version="3.0" exclude-result-prefixes="#all">{top}</xsl:stylesheet>"##)
}

/// BODY as the rule for the document node's.
fn at_root(body: &str) -> String {
    format!(r#"<xsl:template match="/">{body}</xsl:template>"#)
}

const HTML_AI: &str = "http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive";

/// (the cause, what meets it, what uses the construct and does not).
fn cells() -> Vec<(&'static str, String, String)> {
    let r = at_root;
    vec![
        // what the compiler sees
        ("child-document-pattern", format!(r#"<xsl:template match="child::document-node()">x</xsl:template>"#), format!(r#"<xsl:template match="document-node()">x</xsl:template>"#)),
        ("default-namespace-alias", format!(r##"<xsl:namespace-alias stylesheet-prefix="f" result-prefix="#default"/>{}"##, r("<f:a/>")), format!(r#"<xsl:namespace-alias stylesheet-prefix="f" result-prefix="xs"/>{}"#, r("<f:a/>"))),
        ("use-when-on-sort", r(r#"<xsl:for-each select="2, 1"><xsl:sort select="." use-when="false()"/><a/></xsl:for-each>"#), r(r#"<xsl:for-each select="2, 1"><xsl:sort select="." use-when="true()"/><a/></xsl:for-each>"#)),
        ("use-when-base-uri", r(r#"<o use-when="exists(static-base-uri())"/><xsl:if test="1" use-when="exists(static-base-uri())"/>"#), r(r#"<o><xsl:value-of select="exists(static-base-uri())"/></o>"#)),
        ("merge-key-position", r(r#"<xsl:merge><xsl:merge-source select="1 to 2"><xsl:merge-key select="position()"/></xsl:merge-source><xsl:merge-action><a/></xsl:merge-action></xsl:merge>"#), r(r#"<xsl:merge><xsl:merge-source select="1 to 2"><xsl:merge-key select="."/></xsl:merge-source><xsl:merge-action><a/></xsl:merge-action></xsl:merge>"#)),
        ("evaluate-base-uri", r(r#"<o><xsl:evaluate xpath="'static-base-uri()'" base-uri="urn:b"/></o>"#), r(r#"<o><xsl:evaluate xpath="'1'"/></o>"#)),
        ("evaluate-collation", r(&format!(r#"<o xsl:default-collation="{HTML_AI}"><xsl:evaluate xpath="'1'"/></o>"#)), r(&format!(r#"<o xsl:default-collation="{HTML_AI}"><xsl:value-of select="'a' = 'A'"/></o>"#))),
        ("grouping-collation", r(&format!(r#"<o xsl:default-collation="{HTML_AI}"><xsl:for-each-group select="'a', 'A'" group-by="."><g/></xsl:for-each-group></o>"#)), r(&format!(r#"<xsl:for-each-group select="'a', 'A'" group-by="." collation="{HTML_AI}"><g/></xsl:for-each-group>"#))),
        ("key-namespace-nodes", format!(r#"<xsl:key name="k" match="namespace-node()" use="name()"/>{}"#, r(r#"<o><xsl:value-of select="count(key('k', 'xml'))"/></o>"#)), format!(r#"<xsl:key name="k" match="p" use="name()"/>{}"#, r(r#"<o><xsl:value-of select="count(key('k', 'p'))"/></o>"#))),
        ("copy-focus", format!(r#"{}<xsl:template match="p"><xsl:copy><xsl:value-of select="position()"/></xsl:copy></xsl:template>"#, r(r#"<o><xsl:apply-templates select="//p"/></o>"#)), format!(r#"{}<xsl:template match="p"><xsl:copy><xsl:value-of select="p[position() = 1]"/></xsl:copy></xsl:template>"#, r(r#"<o><xsl:apply-templates select="//p"/></o>"#))),
        ("current-mode", format!(r##"<xsl:function name="f:a"><xsl:param name="n"/><xsl:apply-templates select="$n" mode="#current"/></xsl:function>{}"##, r(r#"<o><xsl:sequence select="f:a(//p)"/></o>"#)), format!(r##"{}<xsl:template match="p"><a/></xsl:template>"##, r(r##"<o><xsl:apply-templates select="//p" mode="#current"/></o>"##))),
        ("regex-group-pattern", r(r#"<xsl:analyze-string select="'a'" regex="(a)"><xsl:matching-substring><xsl:for-each-group select="$d//p" group-starting-with="p[. = regex-group(1)]" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><g/></xsl:for-each-group></xsl:matching-substring></xsl:analyze-string>"#).replace("<xsl:analyze", r#"<xsl:variable name="d" select="/"/><xsl:analyze"#), r(r#"<xsl:analyze-string select="'a'" regex="(a)"><xsl:matching-substring><xsl:value-of select="regex-group(1)"/></xsl:matching-substring></xsl:analyze-string>"#)),
        ("strip-space-namespace", format!(r#"<xsl:strip-space elements="p" xpath-default-namespace="urn:f"/><xsl:preserve-space elements="p"/>{}"#, r("<o/>")), format!(r#"<xsl:strip-space elements="p" xpath-default-namespace="urn:f"/><xsl:preserve-space elements="q"/>{}"#, r("<o/>"))),
        ("shadow-standard-attribute", r(r#"<o><xsl:value-of select="//p" _xpath-default-namespace="{''}"/></o>"#), r(r#"<o><xsl:value-of _select="{'//p'}"/></o>"#)),
        // what a run meets
        ("normalization-form", format!(r#"<xsl:output normalization-form="NFC"/>{}"#, r("<o>e&#x301;</o>")), format!(r#"<xsl:output normalization-form="NFC"/>{}"#, r("<o>&#xe9;</o>"))),
        ("items-as-tree", format!(r#"<xsl:output method="json"/>{}"#, r("<o/>")), format!(r#"<xsl:output method="xml"/>{}"#, r("<o/>"))),
        ("html5-prefixes", format!(r#"<xsl:output method="xhtml" html-version="5"/>{}"#, r(r#"<h:html xmlns:h="http://www.w3.org/1999/xhtml"/>"#)), format!(r#"<xsl:output method="xhtml" html-version="5"/>{}"#, r(r#"<html xmlns="http://www.w3.org/1999/xhtml"/>"#))),
        ("doctype-quote", format!(r#"<xsl:output doctype-system='a"b'/>{}"#, r("<o/>")), format!(r#"<xsl:output doctype-system="a'b"/>{}"#, r("<o/>"))),
        ("uri-fragment", r(r##"<xsl:copy-of select="document('doc.xml#top')"/>"##), r(r##"<xsl:copy-of select="document('doc.xml')"/>"##)),
        ("namespace-node-base-uri", r(r#"<o><xsl:value-of select="base-uri(/*/namespace::*[1])"/></o>"#), r(r#"<o><xsl:value-of select="base-uri(/*)"/></o>"#)),
        ("collated-grouping-key", r(r#"<xsl:for-each-group select="'a'" group-by="., 1" composite="yes" collation="http://www.w3.org/2013/collation/UCA?strength=secondary"><g/></xsl:for-each-group>"#), r(r#"<xsl:for-each-group select="'a'" group-by="., 1" composite="yes"><g/></xsl:for-each-group>"#)),
        ("break-in-try", r(r#"<xsl:iterate select="1"><xsl:try><a/><xsl:break/><xsl:catch/></xsl:try></xsl:iterate>"#), r(r#"<xsl:iterate select="1"><a/><xsl:try><xsl:break/><xsl:catch/></xsl:try></xsl:iterate>"#)),
        ("array-skipped", format!(r#"<xsl:mode on-no-match="shallow-skip"/>{}"#, r(r#"<o><xsl:apply-templates select="[1, 2]"/></o>"#)), format!(r#"<xsl:mode on-no-match="deep-skip"/>{}"#, r(r#"<o><xsl:apply-templates select="[1, 2]"/></o>"#))),
    ]
}

/// The source a cell is run over: one with a document type declaration for the
/// entity functions.
fn source(cause: &str) -> &'static str {
    if cause == "unparsed-entity" {
        "<!DOCTYPE d [<!NOTATION gif SYSTEM 'gif'><!ENTITY pic SYSTEM 'a.gif' NDATA gif>]><d><p>1</p></d>"
    } else {
        "<d><p>1</p><p>2</p></d>"
    }
}

fn causes(text: &str, source: &str) -> BTreeSet<String> {
    let (text, source) = (text.to_string(), source.to_string());
    let ran = std::panic::catch_unwind(move || transform(&text, &source).1);
    let Ok(ran) = ran else { return BTreeSet::from(["(an error)".to_string()]) };
    ran.into_iter().map(|n| n.cause).collect()
}

#[test]
fn each_cause_is_announced_where_it_is_met_and_not_beside_it() {
    let mut wrong = Vec::new();
    for (cause, met, beside) in cells() {
        let got = causes(&sheet(&met), source(cause));
        if got != BTreeSet::from([cause.to_string()]) {
            wrong.push(format!("{cause}: met gave {got:?}"));
        }
        let got = causes(&sheet(&beside), source(cause));
        if !got.is_empty() {
            wrong.push(format!("{cause}: beside gave {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Every cause the kernel has a bit for has its cell here.
#[test]
fn every_run_time_cause_has_a_cell() {
    let cells = cells();
    for c in xdm::notice::CAUSES {
        assert!(cells.iter().any(|(cause, ..)| *cause == c.id), "{} has no cell", c.id);
    }
}

#[test]
fn a_notice_names_its_cause_its_section_and_its_place() {
    let (_, n) = transform(&sheet(&at_root(r#"<o/><xsl:copy-of select="base-uri(/*/namespace::*[1])"/><xsl:value-of select="1" _xpath-default-namespace="{''}"/>"#)), DOC);
    let lines: Vec<String> = n.iter().map(ToString::to_string).collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("conformance notice shadow-standard-attribute (XSLT 3.0 §3.13.2) at file:///t/sheet.xsl#/xsl:stylesheet/xsl:template[1]/xsl:value-of[1]: "), "{}", lines[0]);
    assert!(lines[1].starts_with("conformance notice namespace-node-base-uri (F&O 3.1 §2.5) at file:///t/sheet.xsl#/xsl:stylesheet/xsl:template[1]/xsl:copy-of[1]: "), "{}", lines[1]);
}

/// Met a thousand times, said once; and the result is what it is without the
/// notice, which is not asked for.
#[test]
fn a_notice_is_given_once_and_changes_nothing() {
    let text = sheet(&at_root(r#"<o><xsl:for-each select="1 to 1000"><xsl:value-of select="exists(base-uri($d/*/namespace::*[1]))"/></xsl:for-each></o>"#).replace("<o>", r#"<xsl:variable name="d" select="/"/><o>"#));
    let (a, n) = transform(&text, DOC);
    assert_eq!(n.len(), 1);
    assert_eq!(a, transform(&text, DOC).0);
    assert!(a.contains("<o>truetruetrue"), "{}", &a[..80]);
    // a run after it has none of its own
    assert!(transform(&sheet(&at_root("<o/>")), DOC).1.is_empty());
}

/// A nested transformation's notices are the outer one's too, and its own
/// notices do not become those of what is run after it.
#[test]
fn a_nested_transformation_s_notices_are_carried_out() {
    let inner = r#"&lt;xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform'>&lt;xsl:template name='xsl:initial-template'>&lt;xsl:variable name='d'>&lt;a/>&lt;/xsl:variable>&lt;xsl:copy-of select='base-uri($d/a/namespace::*[1])'/>&lt;/xsl:template>&lt;/xsl:stylesheet>"#;
    let body = format!(r#"<o><xsl:sequence select="transform(map{{'stylesheet-text': &quot;{inner}&quot;, 'initial-template': xs:QName('xsl:initial-template')}})?output"/></o>"#);
    assert_eq!(causes(&sheet(&at_root(&body)), DOC), BTreeSet::from(["namespace-node-base-uri".to_string()]));
}

#[test]
fn strict_mode_s_error_is_this_implementation_s_own() {
    assert!(strict(&[]).is_ok());
    let (_, n) = transform(&sheet(&at_root(r#"<xsl:value-of select="1" _xpath-default-namespace="{''}"/>"#)), DOC);
    let e = strict(&n).unwrap_err();
    assert_eq!(e.code, ERROR_CODE);
    let q = e.name.as_ref().expect("a name in a namespace");
    assert_eq!(q.namespace.as_deref(), Some(ERROR_NS));
    assert_ne!(ERROR_NS, "http://www.w3.org/2005/xqt-errors");
    assert!(e.message.contains("shadow-standard-attribute"));
}
