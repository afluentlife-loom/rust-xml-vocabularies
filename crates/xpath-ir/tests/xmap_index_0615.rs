//! cl plan-0615 (decisions 1037 and 1029): cells behind `xslt' (every green
//! tier's `--features xslt' set), each a source-less 3.0 stylesheet whose
//! template `main' is the cell's body, its serialized result held to the CL
//! engine's answer at cl c0ae81f9 (cl plan-0615's instruments/cells.txt and
//! cl-cells.lisp; an error by its code — D14's CL's since cl plan-0628).
//!
//! D, OP:SAME-KEY'S CLASSES (F&O 3.1 §17.1.1). XMap's index (rt/maps.rs)
//! compares a key only with the keys of its class, so two keys that are the
//! same key must share one: a duration is the same key as a duration of
//! another kind that is `eq' to it (F&O 3.1 §8.2, op:duration-equal: PT0S
//! and P0M), which plan-0600's classes — a type's name — kept apart, in
//! map:merge and xsl:map's duplicate check too. The maps of 40 entries are
//! past the index's threshold; the small ones are searched in order.
//!
//! N, CONSTRUCTED ELEMENTS COPIED under cl plan-0603's element-name rule
//! (XDM 3.1 §6.2: an element's own name binds its prefix over an inherited
//! default; XSLT 3.0 §11.9.1 xsl:copy, §11.9.2 xsl:copy-of, the
//! shallow-copy mode, the namespace functions and fn:serialize).
#![cfg(feature = "xslt")]

use xdm::arena::TreeArena;
use xdm::XdmError;
use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::xslt::transform::{run, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};

struct None_;
impl Resources for None_ {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

/// BODY as the template `main' of a source-less 3.0 stylesheet, run from
/// it: the result serialized, or the error's code.
fn result(body: &str) -> Result<String, String> {
    let text = format!(
        r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:map="http://www.w3.org/2005/xpath-functions/map" exclude-result-prefixes="xs map" version="3.0"><xsl:output method="xml" omit-xml-declaration="yes"/><xsl:template name="main">{body}</xsl:template></xsl:stylesheet>"#
    );
    let s = compile_text(&text, "file:///cell.xsl", &None_).map_err(|e: XdmError| e.code)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let out = run(&s, &d, Invocation { template: Some("main".into()), ..Invocation::default() }).map_err(|e| e.code)?;
    let doc = out.tree.expect("a tree");
    weft_xpath_ir::serfn::serialize_document_checked(&doc, &out.params).map_err(|e| e.code)
}

/// (cell, body, CL's answer: Ok the serialization, Err the error's code)
const CELLS: &[(&str, &str, Result<&str, &str>)] = &[
    ("D1", r#"<r><xsl:value-of select="map:size(map:merge((map{xs:dayTimeDuration('PT0S'):1}, map{xs:yearMonthDuration('P0M'):2})))"/></r>"#, Ok("<r>1</r>")),
    ("D2", r#"<r><xsl:value-of select="map:get(map{xs:dayTimeDuration('PT0S'):1}, xs:yearMonthDuration('P0M'))"/></r>"#, Ok("<r>1</r>")),
    ("D3", r#"<r><xsl:value-of select="let $m := map:merge(for $i in 1 to 40 return map{xs:dayTimeDuration('PT'||$i||'S'):$i}) return $m(xs:duration('PT7S'))"/></r>"#, Ok("<r>7</r>")),
    ("D4", r#"<r><xsl:value-of select="map:size(map:put(map:merge(for $i in 1 to 40 return map{xs:yearMonthDuration('P'||$i||'M'):$i}), xs:duration('P1Y'), 0))"/></r>"#, Ok("<r>40</r>")),
    ("D5", r#"<r><xsl:variable name="m" as="map(*)"><xsl:map><xsl:map-entry key="xs:dayTimeDuration('PT0S')" select="1"/><xsl:map-entry key="xs:yearMonthDuration('P0M')" select="2"/></xsl:map></xsl:variable><xsl:value-of select="map:size($m)"/></r>"#, Err("XTDE3365")),
    ("D6", r#"<r><xsl:value-of select="map:size(map:merge((map{xs:duration('P1D'):1}, map{xs:dayTimeDuration('PT24H'):2})))"/></r>"#, Ok("<r>1</r>")),
    ("D7", r#"<r><xsl:value-of select="let $m := map:merge(for $i in 1 to 40 return map{string($i):$i}) return ($m(xs:anyURI('7')), $m(xs:untypedAtomic('8')))"/></r>"#, Ok("<r>7 8</r>")),
    ("D8", r#"<r><xsl:value-of select="let $m := map:merge(for $i in 1 to 40 return map{$i:$i}) return ($m(7.0), $m(xs:float('8')), $m(9e0), $m(xs:byte(10)))"/></r>"#, Ok("<r>7 8 9 10</r>")),
    ("D9", r#"<r><xsl:value-of select="let $m := map:merge((for $i in 1 to 40 return map{$i:$i}, map{0.1:'d', 0.1e0:'x'})) return ($m(0.1), $m(0.1e0), map:size($m))"/></r>"#, Ok("<r>d x 42</r>")),
    ("D10", r#"<r><xsl:value-of select="let $m := map:merge((for $i in 1 to 40 return map{$i:$i}, map{xs:double('NaN'):'n'})) return $m(xs:float('NaN'))"/></r>"#, Ok("<r>n</r>")),
    ("D11", r#"<r><xsl:value-of select="let $m := map:remove(map:merge(for $i in 1 to 40 return map{string($i):$i}), '3') return ($m('3'), $m('4'), map:size($m))"/></r>"#, Ok("<r>4 39</r>")),
    ("D12", r#"<r><xsl:value-of select="let $m := map:put(map:merge(for $i in 1 to 40 return map{$i:$i}), 5.0, 'five') return ($m(5), map:size($m))"/></r>"#, Ok("<r>five 40</r>")),
    ("D13", r#"<r><xsl:value-of select="let $m := map:merge((for $i in 1 to 40 return map{$i:$i}, map{xs:date('2020-01-01'):'a', xs:date('2020-01-01Z'):'b'})) return ($m(xs:date('2020-01-01')), $m(xs:date('2020-01-01Z')), map:size($m))"/></r>"#, Ok("<r>a b 42</r>")),
    // XSLT 3.0 §21.4's XTDE3365 in a 3.0 stylesheet, CL's answer: this
    // port raised XPath 3.1 §3.11.1.1's XQDY0137 until cl plan-0628
    // (decision 1062; cl plan-0615 R3, cl plan-0609 F5)
    ("D14", r#"<r><xsl:value-of select="map:size(map{xs:dayTimeDuration('PT0S'):1, xs:yearMonthDuration('P0M'):2})"/></r>"#, Err("XTDE3365")),
    ("D15", r#"<r><xsl:value-of select="let $m := map:merge(for $i in 1 to 40 return map{xs:dayTimeDuration('PT'||$i||'S'):$i}) return map:contains($m, xs:duration('PT40S'))"/></r>"#, Ok("<r>true</r>")),
    ("D16", r#"<r><xsl:value-of select="let $m := map:merge((for $i in 1 to 40 return map{$i:$i}, map{xs:yearMonthDuration('P0M'):'z'})) return map:size(map:merge(($m, map{xs:dayTimeDuration('PT0S'):'w'})))"/></r>"#, Ok("<r>41</r>")),
    ("D17", r#"<r><xsl:value-of select="count(map:get(map{xs:untypedAtomic('1'):'u'}, 1))"/></r>"#, Ok("<r>0</r>")),
    ("D18", r#"<r><xsl:value-of select="let $m := map:merge((for $i in 1 to 40 return map{'k'||$i:$i}, map{xs:untypedAtomic('1'):'u'})) return count(map:get($m, 1))"/></r>"#, Ok("<r>0</r>")),
    ("D19", r#"<r><xsl:value-of select="count(map:get(map{xs:hexBinary('0F'):'h'}, xs:base64Binary('Dw==')))"/></r>"#, Ok("<r>0</r>")),
    ("D20", r#"<r><xsl:value-of select="let $m := map:merge((for $i in 1 to 40 return map{$i:$i}, map{xs:hexBinary('0F'):'h'})) return count(map:get($m, xs:base64Binary('Dw==')))"/></r>"#, Ok("<r>0</r>")),
    ("D21", r#"<r><xsl:value-of select="let $m := map:merge(for $i in 1 to 40 return map{string($i):$i}) return $m(xs:token('7'))"/></r>"#, Ok("<r>7</r>")),
    ("D22", r#"<r><xsl:value-of select="let $m := map:merge((for $i in 1 to 40 return map{$i:$i}, map{QName('u','p:a'):'q'})) return $m(QName('u','r:a'))"/></r>"#, Ok("<r>q</r>")),
    ("N1", r#"<xsl:variable name="t"><x xmlns="a"><xsl:element name="y" namespace="b"/></x></xsl:variable><out><xsl:copy-of select="$t/*/*"/></out>"#, Ok(r#"<out><y xmlns="b"/></out>"#)),
    ("N2", r#"<xsl:variable name="t"><x xmlns="a"><xsl:element name="y" namespace="b"/></x></xsl:variable><out><xsl:copy-of select="$t/*/*" copy-namespaces="no"/></out>"#, Ok(r#"<out><y xmlns="b"/></out>"#)),
    ("N3", r#"<xsl:variable name="t"><x xmlns="a"><xsl:element name="y" namespace="b"/></x></xsl:variable><out><xsl:value-of select="namespace-uri-for-prefix('', $t/*/*)"/>|<xsl:value-of select="sort(in-scope-prefixes($t/*/*))"/></out>"#, Ok("<out>b| xml</out>")),
    ("N4", r#"<xsl:variable name="t"><x xmlns="a"><xsl:element name="y" namespace="b"><z/></xsl:element></x></xsl:variable><out><xsl:for-each select="$t/*/*"><xsl:copy copy-namespaces="yes"><xsl:copy-of select="*"/></xsl:copy></xsl:for-each></out>"#, Ok(r#"<out><y xmlns="b"><z xmlns="a"/></y></out>"#)),
    ("N5", r#"<xsl:variable name="t"><x xmlns:p="a"><xsl:element name="p:z" namespace="c"/></x></xsl:variable><out><xsl:value-of select="namespace-uri-for-prefix('p', $t/*/*)"/>|<xsl:copy-of select="$t/*/*"/></out>"#, Ok(r#"<out>c|<p:z xmlns:p="c"/></out>"#)),
    ("N6", r#"<xsl:variable name="t"><x xmlns="a" xmlns:q="q"><y/></x></xsl:variable><out><xsl:copy-of select="$t/*/*" copy-namespaces="no"/></out>"#, Ok(r#"<out><y xmlns="a"/></out>"#)),
    ("N7", r#"<xsl:variable name="t"><x xmlns="a"><xsl:element name="y" namespace="b"/></x></xsl:variable><out><xsl:value-of select="serialize($t/*/*)"/></out>"#, Ok(r#"<out>&lt;y xmlns="b"/&gt;</out>"#)),
    ("N8", r#"<xsl:variable name="t"><x xmlns="a"><xsl:element name="y" namespace=""/></x></xsl:variable><out><xsl:value-of select="namespace-uri-for-prefix('', $t/*/*)"/>|<xsl:copy-of select="$t/*/*"/></out>"#, Ok("<out>|<y/></out>")),
    ("N9", r#"<xsl:variable name="t"><x xmlns="a"><xsl:element name="y" namespace="b"><w xmlns=""/></xsl:element></x></xsl:variable><out><xsl:apply-templates select="$t" mode="sc"/></out></xsl:template><xsl:mode name="sc" on-no-match="shallow-copy"/><xsl:template name="unused">"#, Ok(r#"<out><x xmlns="a"><y xmlns="b"><w xmlns=""/></y></x></out>"#)),
    ("N10", r#"<xsl:variable name="t"><x xmlns="a"><xsl:element name="y" namespace="b"/></x></xsl:variable><out><xsl:value-of select="string-join(sort(for $n in $t/*/*/namespace::* return name($n) || '=' || string($n)), ',')"/></out>"#, Ok("<out>=b,xml=http://www.w3.org/XML/1998/namespace</out>")),
];

fn check(prefix: &str) {
    let mut failures = Vec::new();
    for (id, body, want) in CELLS.iter().filter(|(id, _, _)| id.starts_with(prefix)) {
        let got = result(body);
        let got = got.as_ref().map(|s| s.trim_end()).map_err(|e| e.as_str());
        println!("CELL-0615 {id} {got:?}");
        if got != *want {
            failures.push(format!("{id}: {got:?}, CL {want:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("; "));
}

#[test]
fn same_key_classes_hold_every_same_key_together() {
    check("D");
}

#[test]
fn constructed_elements_copy_as_cl_does() {
    check("N");
}
