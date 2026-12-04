//! cl plan-0732 (decision 1256): what cl plan-0727 announced as known to be
//! evaluated wrongly and this plan put right. Each class has its stylesheets,
//! the result the specification requires of each, and no conformance notice.
#![cfg(feature = "xslt")]

use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::serfn::serialize_document_checked;
use weft_xpath_ir::xslt::transform::{run, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::rt::Item;
use xdm::Document;

struct Host;

impl Resources for Host {
    fn read(&self, _: &str) -> Option<Vec<u8>> {
        None
    }
}

impl weft_xpath_ir::ctx::DocSource for Host {
    fn path_of(&self, uri: &str) -> Option<String> {
        uri.ends_with("/doc.xml").then(|| "/t/doc.xml".to_string())
    }
    fn bytes(&self, _: &str) -> Option<&[u8]> {
        Some(b"<d><p>1</p></d>")
    }
    fn uri_of(&self, path: &str) -> String {
        format!("file://{path}")
    }
}

static HOST: Host = Host;

/// The result of the declarations TOP over SOURCE, or its error's code; and
/// the notices it came with.
fn transform(top: &str, source: &str) -> (String, Vec<String>) {
    let text = format!(
        r##"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:f="urn:f" xmlns:err="http://www.w3.org/2005/xqt-errors" version="3.0" exclude-result-prefixes="#all">{top}</xsl:stylesheet>"##
    );
    let sheet = match compile_text(&text, "file:///t/sheet.xsl", &HOST) {
        Ok(s) => s,
        Err(e) => return (format!("{} {}", e.code, e.message), Vec::new()),
    };
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&HOST);
    let doc: &Document = arena.alloc(Document::parse_at(source, "file:///t/source.xml").unwrap());
    let inv = Invocation { source: Some(Item::Node(weft_xpath_ir::xslt::transform::strip(&sheet, doc, &d).root_ref())), ..Invocation::default() };
    let out = match run(&sheet, &d, inv) {
        Ok(o) => o,
        Err(e) => return (format!("{} {}", e.code, e.message), Vec::new()),
    };
    let t = serialize_document_checked(out.tree.as_ref().unwrap(), &out.params).unwrap_or_else(|e| format!("{} {}", e.code, e.message));
    (t.strip_prefix(r#"<?xml version="1.0" encoding="UTF-8"?>"#).unwrap_or(&t).to_string(), sheet.noticed(&out.notices).into_iter().map(|n| n.cause).collect())
}

/// BODY as the rule for the document node's.
fn at_root(body: &str) -> String {
    format!(r#"<xsl:template match="/">{body}</xsl:template>"#)
}

const SOURCE: &str = "<d><p>1</p><p>2</p></d>";

/// Each of CELLS, (the declarations, the source, the result), so and with no
/// notice; all that are not, said at once.
fn all(cells: &[(String, &str, &str)]) {
    let wrong: Vec<String> = cells
        .iter()
        .filter_map(|(top, source, want)| {
            let (got, notices) = transform(top, source);
            (got != *want || !notices.is_empty()).then(|| format!("{top}\n   got {got}\n  want {want}\n  {notices:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// number-sequence, number-language: XSLT 3.0 §12.4 (Number to String
/// Conversion Attributes).
#[test]
fn numbers_in_the_sequence_and_the_language_asked_for() {
    let n = |value: &str, a: &str| at_root(&format!(r#"<o><xsl:for-each select="{value}"><xsl:number value="." {a}/></xsl:for-each></o>"#));
    all(&[
        (n("0, 1, 20, 21, 50, 51", r#"format="&#x2460; ""#), SOURCE, "<o>⓪ ① ⑳ ㉑ ㊿ 51 </o>"),
        (at_root(r#"<o><xsl:number value="1 to 3" format="(&#x2474;)"/></o>"#), SOURCE, "<o>(⑴.⑵.⑶)</o>"),
        (n("0, 1, 9, 10", r#"format="&#x1F101; ""#), SOURCE, "<o>🄁 🄂 🄊 10 </o>"),
        (n("1, 18, 24, 26", r#"format="&#x3B1; ""#), SOURCE, "<o>α ς ψ αα </o>"),
        (n("1, 18, 24, 25", r#"format="&#x391; ""#), SOURCE, "<o>Α Σ Ω ΑΑ </o>"),
        // decimal digits of another family, as wide as the token and grouped
        (n("7, 1234", r#"format="&#x660;&#x660;&#x661; " grouping-size="3" grouping-separator=",""#), SOURCE, "<o>٠٠٧ ١,٢٣٤ </o>"),
        // a token that starts no sequence is the token 1: no padding
        (n("7", r#"format="&#x5D0;""#), SOURCE, "<o>7</o>"),
        // an integer is exact, however large
        (n("9007199254740993, 1234567890123456789012", r#"format="1 " grouping-size="3" grouping-separator=",""#), SOURCE, "<o>9,007,199,254,740,993 1,234,567,890,123,456,789,012 </o>"),
        (n("3, 21", r#"format="w " lang="de""#), SOURCE, "<o>drei ein\u{ad}und\u{ad}zwanzig </o>"),
        (n("3", r#"format="Ww" lang="it" ordinal="%spellout-ordinal-feminine""#), SOURCE, "<o>Terza</o>"),
        (n("3", r#"format="w" lang="de" ordinal="-er""#), SOURCE, "<o>dritter</o>"),
        // a language CLDR has no rules for here: the section leaves it to the implementation
        (n("3", r#"format="w" lang="zz" ordinal="yes""#), SOURCE, "<o>third</o>"),
        // fn:format-integer reads the same table, its Greek without a final sigma
        (at_root(r#"<o><xsl:value-of select="(1, 11, 30) ! format-integer(., '&#x2776;'), format-integer(18, '&#x3B1;')"/></o>"#), SOURCE, "<o>❶ ⓫ 30 σ</o>"),
    ]);
}

/// snapshot: XSLT 3.0 §18.4 (fn:snapshot).
#[test]
fn a_snapshot_keeps_the_ancestors() {
    let s = r#"<d xml:base="http://e.org/a/" c="3"><q/><p n="1">x<b/></p><p n="2"/></d>"#;
    let v = |e: &str| at_root(&format!(r#"<o><xsl:value-of select="{e}" separator="|"/></o>"#));
    all(&[
        (v("snapshot(//p[1])/ancestor-or-self::*/name()"), s, "<o>d|p</o>"),
        (v("snapshot(//p[1])/../@c"), s, "<o>3</o>"),
        (v("count(snapshot(//p[1])/../*), count(snapshot(//p[1])/node())"), s, "<o>1|2</o>"),
        (v("snapshot(//p[1]/@n)/../../name(), snapshot(//p[1]/@n)/../node() => count()"), s, "<o>d|0</o>"),
        (v("snapshot(//p[1]/text())/ancestor::*/@*/string()"), s, "<o>http://e.org/a/|3|1</o>"),
        (v("base-uri(snapshot(//b)), base-uri(snapshot(//q)/root())"), s, "<o>http://e.org/a/|file:///t/source.xml</o>"),
        (v("root(snapshot(//b)) instance of document-node(), snapshot(//b) is //b, snapshot((1, 'a'))"), s, "<o>true|false|1|a</o>"),
        (v("count(snapshot(/)//*), name(snapshot(//q/namespace::xml)/..)"), s, "<o>5|q</o>"),
        (format!(r#"<xsl:template match="/"><o><xsl:apply-templates select="snapshot(//b)"/></o></xsl:template><xsl:template match="d/p/b">1</xsl:template>"#), s, "<o>1</o>"),
        // a copy has the values of the accumulators at the node copied
        (
            format!(
                r#"<xsl:mode use-accumulators="n"/><xsl:accumulator name="n" initial-value="0"><xsl:accumulator-rule match="p" select="$value + 1"/></xsl:accumulator>{}"#,
                v("snapshot(//p[2])/accumulator-before('n'), snapshot(//p[2])/../accumulator-after('n'), copy-of(//p[2])/accumulator-before('n'), copy-of(/)//b/accumulator-before('n'), snapshot(copy-of(//d)//p[2])/accumulator-before('n')")
            ),
            s,
            "<o>2|2|2|1|2</o>",
        ),
    ]);
}

/// inherit-namespaces, and undeclare-prefixes, which shows it: XSLT 3.0 §5.7.1
/// (Constructing Complex Content), Serialization 3.1 §5.1.8 (XML Output Method:
/// the undeclare-prefixes Parameter).
#[test]
fn a_child_inherits_no_namespace_where_none_is_to_be() {
    let seen = |make: &str| at_root(&format!(r#"<xsl:variable name="v">{make}</xsl:variable><o><xsl:value-of select="$v//b/string-join(sort(in-scope-prefixes(.)), ' '), $v//c/string-join(sort(in-scope-prefixes(.)), ' ')" separator="|"/></o>"#));
    let out = |make: &str| format!(r#"<xsl:output version="1.1" undeclare-prefixes="yes" omit-xml-declaration="yes"/>{}"#, at_root(make));
    all(&[
        (seen(r#"<a xmlns:p="urn:p" xsl:inherit-namespaces="no"><xsl:element name="b"><xsl:element name="c"/></xsl:element></a>"#), SOURCE, "<o>xml|xml</o>"),
        (seen(r#"<a xmlns:p="urn:p"><xsl:element name="b"><xsl:element name="c"/></xsl:element></a>"#), SOURCE, "<o>p xml|p xml</o>"),
        (seen(r#"<xsl:element name="p:a" namespace="urn:p" inherit-namespaces="no"><b xmlns:q="urn:q"><c/></b></xsl:element>"#), SOURCE, "<o>q xml|q xml</o>"),
        (seen(r#"<xsl:for-each select="*"><xsl:copy inherit-namespaces="no"><xsl:element name="b"><xsl:element name="c"/></xsl:element></xsl:copy></xsl:for-each>"#), r#"<d xmlns:p="urn:p"/>"#, "<o>xml|xml</o>"),
        // a literal result element has the stylesheet's bindings for its own
        (seen(r#"<a xmlns:p="urn:p" xsl:inherit-namespaces="no"><b><c/></b></a>"#), SOURCE, "<o>p xml|p xml</o>"),
        // the copy of one that has none has none
        (seen(r#"<xsl:variable name="w"><a xmlns:p="urn:p" xsl:inherit-namespaces="no"><xsl:element name="b"><xsl:element name="c"/></xsl:element></a></xsl:variable><xsl:copy-of select="$w"/>"#), SOURCE, "<o>xml|xml</o>"),
        (seen(r#"<xsl:variable name="w"><b xmlns:p="urn:p"><c/></b></xsl:variable><xsl:copy-of select="$w" copy-namespaces="no"/>"#), SOURCE, "<o>xml|xml</o>"),
        (out(r#"<a xmlns:p="urn:p" xsl:inherit-namespaces="no"><xsl:element name="b"><xsl:element name="c"/></xsl:element></a>"#), SOURCE, r#"<a xmlns:p="urn:p"><b xmlns:p=""><c/></b></a>"#),
        (at_root(r#"<a xmlns:p="urn:p" xsl:inherit-namespaces="no"><xsl:element name="b"><xsl:element name="c"/></xsl:element></a>"#), SOURCE, r#"<a xmlns:p="urn:p"><b><c/></b></a>"#),
        (at_root(r#"<a xmlns="urn:d" xsl:inherit-namespaces="no"><xsl:element name="q:b" namespace="urn:q"/></a>"#), SOURCE, r#"<a xmlns="urn:d"><q:b xmlns:q="urn:q" xmlns=""/></a>"#),
    ]);
}

/// unparsed-entity: XSLT 3.0 §20.4.2 (fn:unparsed-entity-uri) and §20.4.3
/// (fn:unparsed-entity-public-id).
#[test]
fn unparsed_entities_are_kept() {
    let s = r#"<!DOCTYPE d [<!NOTATION gif SYSTEM "g"><!ENTITY a "text"><!ENTITY pic PUBLIC "-//E//  a
 picture//EN" "img/p.gif" NDATA gif><!ENTITY pic SYSTEM "later.gif" NDATA gif><!ENTITY far SYSTEM "http://e.org/f.gif" NDATA gif>]><d><p>&a;</p></d>"#;
    let v = |e: &str| at_root(&format!(r#"<o><xsl:value-of select="{e}" separator="|"/></o>"#));
    all(&[
        (v("unparsed-entity-uri('pic'), unparsed-entity-public-id('pic'), unparsed-entity-uri('far'), unparsed-entity-public-id('far')"), s, "<o>file:///t/img/p.gif|-//E// a picture//EN|http://e.org/f.gif|</o>"),
        (v("unparsed-entity-uri('a'), unparsed-entity-uri('none'), unparsed-entity-uri('pic', //p) instance of xs:anyURI"), s, "<o>||true</o>"),
        (at_root(r#"<xsl:variable name="v" as="document-node()"><xsl:copy/></xsl:variable><xsl:variable name="w" as="document-node()"><xsl:copy-of select="."/></xsl:variable><o><xsl:value-of select="unparsed-entity-public-id('pic', $v), unparsed-entity-public-id('pic', $w), unparsed-entity-public-id('pic', copy-of(/)), unparsed-entity-public-id('pic', snapshot(//p))" separator="|"/></o>"#), s, "<o>-//E// a picture//EN|-//E// a picture//EN|-//E// a picture//EN|-//E// a picture//EN</o>"),
        (format!(r#"<xsl:strip-space elements="*"/>{}"#, v("unparsed-entity-uri('pic')")), s, "<o>file:///t/img/p.gif</o>"),
        (at_root(r#"<xsl:variable name="v" as="element()"><a/></xsl:variable><o><xsl:try select="unparsed-entity-uri('pic', $v)"><xsl:catch select="local-name-from-QName($err:code)"/></xsl:try><xsl:try select="unparsed-entity-public-id('pic', $v)"><xsl:catch select="local-name-from-QName($err:code)"/></xsl:try></o>"#), s, "<o>XTDE1370 XTDE1380</o>"),
    ]);
}

/// divided-text, preserved-whitespace: XSLT 3.0 §4.3 (Stylesheet Stripping).
#[test]
fn the_whitespace_of_a_stylesheet() {
    all(&[
        (at_root("<o>a;<!-- c --> <b/><?p?> x</o>"), SOURCE, "<o>a; <b/> x</o>"),
        (at_root("<o><!-- c --> <b/> <?p?> <c/></o>"), SOURCE, "<o><b/><c/></o>"),
        (at_root(r#"<o><xsl:for-each select="1" xml:space="preserve"> <xsl:sort/> <a/></xsl:for-each></o>"#), SOURCE, "<o> <a/></o>"),
        (r#"<xsl:template match="/" xml:space="preserve"> <xsl:context-item use="required"/> <xsl:param name="p" select="1"/><o/></xsl:template>"#.to_string(), SOURCE, "<o/>"),
    ]);
}

/// item-separator: Serialization 3.1 §2 (Sequence Normalization).
#[test]
fn the_items_are_separated_as_asked() {
    let o = |sep: &str, body: &str| format!(r#"<xsl:output method="xml" omit-xml-declaration="yes" item-separator="{sep}"/>{}"#, at_root(body));
    all(&[
        (o("~", r#"<xsl:sequence select="1 to 3"/>"#), SOURCE, "1~2~3"),
        (o("~", r#"<xsl:comment>a</xsl:comment><xsl:sequence select="1, '', 2"/><o><xsl:sequence select="3, 4"/></o>x"#), SOURCE, "<!--a-->~1~~2~<o>3 4</o>~x"),
        (o("~", r#"<xsl:copy-of select="$d"/><xsl:copy><a/><b/></xsl:copy>"#) + r#"<xsl:variable name="d"><a/><b/></xsl:variable>"#, SOURCE, "<a/><b/>~<a/><b/>"),
        (o("#absent", r#"<xsl:sequence select="1 to 3"/>"#), SOURCE, "1 2 3"),
        (o("~", r##"<xsl:result-document item-separator="#absent"><xsl:sequence select="1 to 3"/></xsl:result-document>"##), SOURCE, "1 2 3"),
        (o("~", r#"<xsl:result-document item-separator="{'|'}"><xsl:sequence select="1 to 3"/></xsl:result-document>"#), SOURCE, "1|2|3"),
    ]);
}

/// result-document-names, result-document-character-maps, text-character-map:
/// XSLT 3.0 §25.1 (Creating Secondary Results), XSLT 3.0 §26 (Serialization), XSLT 3.0 §26.1
/// (Character Maps).
#[test]
fn what_a_result_document_says_of_its_output() {
    let m = |name: &str, c: &str, to: &str| format!(r#"<xsl:character-map name="{name}"><xsl:output-character character="{c}" string="{to}"/></xsl:character-map>"#);
    let (a, b, ab) = (m("a", "a", "1"), m("b", "b", "2"), m("c", "a", "3"));
    let xml = r#"<xsl:output omit-xml-declaration="yes""#;
    all(&[
        (format!(r#"{a}{b}{ab}{xml} use-character-maps="a b"/>{}"#, at_root(r#"<xsl:result-document use-character-maps="c"><o>ab</o></xsl:result-document>"#)), SOURCE, "<o>32</o>"),
        (format!(r#"{a}<xsl:character-map name="u" use-character-maps="a"/>{}"#, at_root(r#"<xsl:result-document use-character-maps="u" omit-xml-declaration="yes"><o>ab</o></xsl:result-document>"#)), SOURCE, "<o>1b</o>"),
        (format!(r#"{a}<xsl:output method="text" use-character-maps="a"/>{}"#, at_root("<o>&lt;ab</o>")), SOURCE, "<1b"),
        // two xsl:output declarations: the maps of both, the names of both
        (format!(r#"{a}{b}{xml} use-character-maps="a" cdata-section-elements="x"/><xsl:output use-character-maps="b" cdata-section-elements="y"/>{}"#, at_root("<o>ab<x>.</x><y>.</y></o>")), SOURCE, "<o>12<x><![CDATA[.]]></x><y><![CDATA[.]]></y></o>"),
        // names by the namespaces in scope on the instruction
        (format!(r#"{xml} name="f:o" cdata-section-elements="x"/>{}"#, at_root(r#"<xsl:result-document xmlns:g="urn:f" format="g:o" cdata-section-elements="g:a"><o><x>.</x><g:a>.</g:a><a>.</a></o></xsl:result-document>"#)), SOURCE, r#"<o><x><![CDATA[.]]></x><g:a xmlns:g="urn:f"><![CDATA[.]]></g:a><a>.</a></o>"#),
        (format!(r#"{xml} doctype-system="s"/>{}"#, at_root(r#"<xsl:result-document doctype-system=""><o/></xsl:result-document>"#)), SOURCE, "<o/>"),
    ]);
}

/// error-no-namespace, message-error-value: XSLT 3.0 §8.3 (Try/Catch), F&O 3.1
/// §3.1.1 (fn:error). Decision 1286.
#[test]
fn an_error_is_caught_by_its_own_name() {
    let t = |raise: &str, catch: &str| at_root(&format!("<o><xsl:try>{raise}{catch}</xsl:try></o>"));
    let error = |q: &str| format!(r#"<xsl:sequence select="error({q}, 'why', (1, 2))"/>"#);
    let name = r#"select="namespace-uri-from-QName($err:code), prefix-from-QName($err:code), local-name-from-QName($err:code)""#;
    all(&[
        (t(&error("xs:QName('f:MINE')"), r#"<xsl:catch errors="f:MINE" select="1"/><xsl:catch select="2"/>"#), SOURCE, "<o>1</o>"),
        (t(&error("xs:QName('f:MINE')"), r#"<xsl:catch errors="err:MINE MINE err:* *:OTHER" select="1"/><xsl:catch errors="f:*" select="2"/>"#), SOURCE, "<o>2</o>"),
        (t(&error("xs:QName('f:MINE')"), &format!("<xsl:catch {name}/>")), SOURCE, "<o>urn:f f MINE</o>"),
        (t(&error("QName('', 'mine')"), r#"<xsl:catch errors="err:mine" select="1"/><xsl:catch errors="mine" select="$err:code eq QName('', 'mine')"/>"#), SOURCE, "<o>true</o>"),
        (t(&error("()"), &format!("<xsl:catch {name}/>")), SOURCE, "<o>http://www.w3.org/2005/xqt-errors err FOER0000</o>"),
        (t(r#"<xsl:sequence select="1 div 0"/>"#, r#"<xsl:catch errors="FOAR0001" select="1"/><xsl:catch errors="err:FOAR0001" select="2, $err:value"/>"#), SOURCE, "<o>2</o>"),
        (t(&error("xs:QName('f:MINE')"), r#"<xsl:catch select="$err:value, $err:description"/>"#), SOURCE, "<o>1 2 why</o>"),
        (t(r#"<xsl:message terminate="yes" error-code="f:M"><m>x</m></xsl:message>"#, r#"<xsl:catch errors="f:M" select="$err:value instance of document-node(), $err:value/m/string()"/>"#), SOURCE, "<o>true x</o>"),
        (t(r#"<xsl:assert test="false()">no</xsl:assert>"#, r#"<xsl:catch errors="err:XTMM9001" select="string($err:value)"/>"#), SOURCE, "<o>no</o>"),
    ]);
}

/// key-content: XSLT 3.0 §20.2.1 (The xsl:key Declaration).
#[test]
fn a_key_whose_value_is_its_content() {
    let k = |body: &str| format!(r#"<xsl:key name="k" match="p">{body}</xsl:key>{}"#, at_root(r#"<o><xsl:value-of select="count(key('k', '1')), count(key('k', '2')), count(key('k', 'z'))"/></o>"#));
    all(&[
        (k(r#"<xsl:sequence select="string(.), 'z'"/>"#), SOURCE, "<o>1 1 2</o>"),
        (k(r#"<xsl:value-of select="."/><xsl:for-each select=".[. = '2']">z</xsl:for-each>"#), SOURCE, "<o>1 1 1</o>"),
    ]);
}

/// document-uri: F&O 3.1 §2.6 (fn:document-uri).
#[test]
fn the_sources_document_uri() {
    let v = |e: &str| at_root(&format!(r#"<o><xsl:value-of select="{e}"/></o>"#));
    all(&[
        (v("document-uri(/), doc(document-uri(/)) is /, document('source.xml') is /"), SOURCE, "<o>file:///t/source.xml true true</o>"),
        (format!(r#"<xsl:strip-space elements="*"/>{}"#, v("document-uri(/), doc(document-uri(/)) is /")), SOURCE, "<o>file:///t/source.xml true</o>"),
        (at_root(r#"<xsl:variable name="v"><a/></xsl:variable><o><xsl:value-of select="count(document-uri($v)), count(document-uri(copy-of(/)))"/></o>"#), SOURCE, "<o>0 0</o>"),
    ]);
}

/// pattern-parentless, pattern-intersect: XSLT 3.0 §5.5.3 (The Meaning of a
/// Selection Pattern).
#[test]
fn a_pattern_is_its_equivalent_expression() {
    let tree = r#"<xsl:variable name="n" as="element()"><x><a>1</a><z><a>2</a><b>3</b></z></x></xsl:variable><xsl:mode on-no-match="shallow-skip"/>"#;
    let m = |pattern: &str| format!(r#"{tree}<xsl:template match="{pattern}" priority="2">[<xsl:value-of select="name(), string()"/>]<xsl:apply-templates/></xsl:template>{}"#, at_root(r#"<o><xsl:apply-templates select="$n"/></o>"#));
    all(&[
        (m("x/(a|b)"), SOURCE, "<o>[a 1]</o>"),
        (m("(x|z)/(a|b)"), SOURCE, "<o>[a 1][a 2][b 3]</o>"),
        (m("(x|a)[1]"), SOURCE, "<o>[x 123][a 2]</o>"),
        (m("x/(descendant::a except child::a)"), SOURCE, "<o>[a 2]</o>"),
        (m("descendant::a except child::a"), SOURCE, "<o>[a 2]</o>"),
        (m("a except z/a"), SOURCE, "<o>[a 1][a 2]</o>"),
        (m("descendant::a intersect child::a"), SOURCE, "<o>[a 1][a 2]</o>"),
        (m("x/z/a intersect a"), SOURCE, "<o/>"),
        (m("* except a"), SOURCE, "<o>[x 123][z 23][b 3]</o>"),
        (format!(r#"<xsl:variable name="n" as="attribute()"><xsl:attribute name="a">1</xsl:attribute></xsl:variable><xsl:template match="(@a|@b)[1]">A</xsl:template>{}"#, at_root(r#"<o><xsl:apply-templates select="$n"/></o>"#)), SOURCE, "<o>A</o>"),
    ]);
}

/// simple-content, document-node-atoms: XSLT 3.0 §5.7.1 and §5.7.2
/// (Constructing Complex Content, Constructing Simple Content).
#[test]
fn what_separates_the_items_of_content() {
    all(&[
        (at_root(r#"<o><xsl:comment><xsl:sequence select="1, 2"/><xsl:text>a</xsl:text><xsl:text>b</xsl:text></xsl:comment></o>"#), SOURCE, "<o><!--1 2 ab--></o>"),
        (at_root(r#"<o><xsl:processing-instruction name="p"><xsl:sequence select="1, 2"/></xsl:processing-instruction></o>"#), SOURCE, "<o><?p 1 2?></o>"),
        (at_root(r#"<o><xsl:attribute name="a"><xsl:sequence select="1, 2"/></xsl:attribute></o>"#), SOURCE, r#"<o a="12"/>"#),
        (at_root(r#"<o><xsl:for-each select="1, 2"><xsl:document><xsl:sequence select=". , ."/></xsl:document></xsl:for-each></o>"#), SOURCE, "<o>1 12 2</o>"),
    ]);
}

/// pattern-id, id-in-constructed-tree: XSLT 3.0 §4.4.2 (Stripping Whitespace
/// from a Source Tree), xml:id 1.0 §4, F&O 3.1 §14.5.4 (fn:id).
#[test]
fn the_ids_of_a_stripped_and_of_a_constructed_tree() {
    let dtd = r#"<!DOCTYPE d [<!ATTLIST p i ID #IMPLIED r IDREF #IMPLIED>]><d> <p i="x">1</p> <p r="x">2</p></d>"#;
    all(&[
        (format!(r#"<xsl:strip-space elements="*"/><xsl:template match="id('x')">M</xsl:template><xsl:template match="id('x')/text()">T</xsl:template>{}"#, at_root(r#"<o><xsl:apply-templates select="//p, //text()"/><xsl:value-of select="count(idref('x'))"/></o>"#)), dtd, "<o>M2T21</o>"),
        (at_root(r#"<xsl:variable name="v"><a xml:id="d">3</a></xsl:variable><o><xsl:value-of select="id('d', $v)"/></o>"#), SOURCE, "<o>3</o>"),
    ]);
}

/// forwards-008: XSLT 3.0 §3.10 (Forwards Compatible Processing).
#[test]
fn an_unknown_declaration_is_ignored_with_its_use_when() {
    all(&[(format!(r#"<xsl:new version="4.0" use-when="f:nothing()"/>{}"#, at_root("<o/>")), SOURCE, "<o/>")]);
}

/// XSLT 3.0 §9.5 (Global Variables and Parameters): a static parameter's
/// value is one value, in the static expressions and in the run.
#[test]
fn a_static_parameters_given_value_is_the_runs_too() {
    let sheet = |p: &str| format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" exclude-result-prefixes="xs"><xsl:param name="p" static="yes" {p}/><xsl:template name="xsl:initial-template"><o s="{{$p}}" _c="{{$p}}"><xsl:value-of select="$p"/><xsl:text use-when="$p = 'given'">!</xsl:text></o></xsl:template></xsl:stylesheet>"#);
    for (p, v, want) in [("select=\"'own'\"", Some("given"), r#"<o s="given" _c="given">given!</o>"#), ("required=\"yes\"", Some("given"), r#"<o s="given" _c="given">given!</o>"#), ("select=\"'own'\"", None, r#"<o s="own" _c="own">own</o>"#)] {
        let statics: Vec<(String, Vec<xdm::AtomicValue>)> = v.map(|v| ("p".to_string(), vec![xdm::AtomicValue::string(v)])).into_iter().collect();
        let sheet = weft_xpath_ir::xslt::compile::compile_text_with(&sheet(p), "file:///t/s.xsl", &HOST, &statics).expect("it compiles");
        let arena = TreeArena::new();
        let mut d = Dyn::empty();
        d.arena = Some(&arena);
        let inv = Invocation { template: Some("Q{http://www.w3.org/1999/XSL/Transform}initial-template".into()), ..Default::default() };
        let out = run(&sheet, &d, inv).expect("it runs");
        assert_eq!(serialize_document_checked(&out.tree.expect("a tree"), &out.params).expect("serialized").split("?>").last(), Some(want));
    }
}
