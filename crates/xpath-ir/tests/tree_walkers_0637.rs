//! cl plan-0637 (decision 1074; cl plan-0627 R2): THE TREE WALKERS over a
//! source nested a million deep, held by cells (behind `xslt', in every
//! tier's `--features xslt' set: natively, on wasm32-wasip1 and on a
//! page's wasm32-unknown-unknown).
//!
//! Until cl plan-0637 the kernel's walks over a tree recursed a level an
//! element and passed no recursion door (cl plan-0627 F5): a deeply nested
//! source, which route A parses to a million levels in every tier, aborted
//! the process natively (the descendant axis at 86,758 nested elements on
//! an 8 MB thread, xsl:copy-of with its serialization at 12,413) and
//! trapped on a page (6,863 and 2,475). Each now keeps its pending work on
//! a worklist (xdm::pending::Pending; CL plan-0605's pattern), making the
//! recursion's visits in its order: the descendant axis (NodeRef's
//! collect_descendants and any_descendant, xpath-ir's descendant step), a
//! node's string value (each_text), the copies (rt::copy_node, the strip's,
//! copy-namespaces="no", fn:parse-xml-fragment's, fn:serialize's), the
//! serializer (write_node, its namespace scope searched by the frames that
//! declare), fn:deep-equal (pairs in lockstep), the accumulators' walk and
//! fn:xml-to-json (its check and its writer). Each cell here runs on the
//! test's own thread (2 MB natively) at DEEP; cl plan-0637's probe measures
//! the 8 MB main thread and the tiers.
#![cfg(feature = "xslt")]

use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::xslt::transform::{run, strip, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::builder::Builder;
use xdm::rt::Item;
use xdm::serialize::{serialize_xml, Method, SerializationParams};
use xdm::{Document, Visit, XdmError};

struct None_;
impl Resources for None_ {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

const XSL: &str = "xmlns:xsl='http://www.w3.org/1999/XSL/Transform'";

/// Deeper than any tier's recursion reached at the base (wasm32-wasip1's
/// 64 MiB linear stack answered the descendant axis to 1,000,000 and
/// copied to 466,009).
const DEEP: usize = 1_000_000;

/// N nested elements a, INNER innermost.
fn nested_with(n: usize, inner: &str) -> String {
    let mut s = String::with_capacity(n * 7 + inner.len());
    for _ in 0..n {
        s.push_str("<a>");
    }
    s.push_str(inner);
    for _ in 0..n {
        s.push_str("</a>");
    }
    s
}

fn nested(n: usize) -> String {
    nested_with(n, "x")
}

/// The stylesheet BODY's root template over SOURCE (none: the initial
/// template), its principal result serialized.
fn transform(version: &str, extra: &str, body: &str, source: Option<&str>) -> Result<String, XdmError> {
    let entry = if source.is_some() { "match='/'" } else { "name='xsl:initial-template'" };
    let xsl = format!("<xsl:stylesheet {XSL} version='{version}'>{extra}<xsl:template {entry}>{body}</xsl:template></xsl:stylesheet>");
    let sheet = compile_text(&xsl, "file:///w.xsl", &None_)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let source = match source {
        Some(s) => {
            let doc: &Document = arena.alloc(Document::parse_at(s, "file:///w.xml")?);
            Some(Item::Node(strip(&sheet, doc, &d).root_ref()))
        }
        None => None,
    };
    let out = run(&sheet, &d, Invocation { source, ..Invocation::default() })?;
    weft_xpath_ir::serfn::serialize_document_checked(out.tree.as_ref().expect("a tree"), &out.params)
}

fn value_of(version: &str, extra: &str, select: &str, source: Option<&str>) -> String {
    let out = transform(version, extra, &format!("<out><xsl:value-of select=\"{select}\"/></out>"), source).expect("an answer");
    let start = out.find("<out>").expect("<out>") + 5;
    out[start..out.rfind("</out>").expect("</out>")].to_string()
}

#[test]
fn the_walk_visits_as_the_recursion_did() {
    let doc = Document::parse("<r><a>t<b/></a><!--c--><a/></r>").unwrap();
    let mut seen = Vec::new();
    let _ = doc.root_ref().walk::<()>(|v| {
        let (tag, n) = match v {
            Visit::Enter(n) => ("+", n),
            Visit::Leave(n) => ("-", n),
        };
        seen.push(format!("{tag}{}", n.name().map(|q| q.local.to_string()).unwrap_or_else(|| format!("{:?}", n.kind()))));
        Ok(true)
    });
    assert_eq!(seen.join(" "), "+Document +r +a +Text -Text +b -b -a +Comment -Comment +a -a -r -Document");
    // refused children are left whole, the node still left
    let mut seen = Vec::new();
    let _ = doc.root_ref().walk::<()>(|v| {
        if let Visit::Enter(n) = v {
            seen.push(n.document_order());
            return Ok(n.name().map_or(true, |q| &*q.local != "a"));
        }
        Ok(false)
    });
    assert_eq!(seen.len(), 5, "the document, r, two a, the comment: {seen:?}");
    // an error ends the walk
    let mut entered = 0;
    let r = doc.root_ref().walk(|v| match v {
        Visit::Enter(_) => {
            entered += 1;
            if entered == 3 { Err("stop") } else { Ok(true) }
        }
        Visit::Leave(_) => Ok(false),
    });
    assert_eq!((r, entered), (Err("stop"), 3));
}

#[test]
fn the_descendant_axis_a_million_deep() {
    let doc = Document::parse(&nested(DEEP)).unwrap();
    let root = doc.root_ref();
    assert_eq!(root.descendants().len(), DEEP + 1, "every element and the text");
    assert!(root.any_descendant(|n| n.kind() == xdm::NodeKind::Text));
    assert!(!root.any_descendant(|n| n.kind() == xdm::NodeKind::Comment));
    assert_eq!(value_of("1.0", "", "count(//a)", Some(&nested(DEEP))), DEEP.to_string());
}

#[test]
fn a_string_value_a_million_deep() {
    let doc = Document::parse(&nested(DEEP)).unwrap();
    assert_eq!(doc.root_ref().string_value(), "x");
    assert_eq!(doc.root().string_value(), "x", "the owned handle's");
    let before = xdm::metered::hold(Some(xdm::metered::Ceiling { base: 0, bytes: 1 << 40 }));
    let asked = doc.root_ref().string_value_asked();
    xdm::metered::hold(before);
    assert_eq!(asked.unwrap(), "x", "its size read first under a ceiling");
    let text = serialize_xml(&doc.root(), &SerializationParams { method: Method::Text, ..SerializationParams::default() });
    assert_eq!(text, "x", "the text method");
    assert_eq!(value_of("1.0", "", "string-length(string(/))", Some(&nested(DEEP))), "1");
}

#[test]
fn a_copy_and_its_serialization_a_million_deep() {
    let text = nested(DEEP);
    let doc = Document::parse(&text).unwrap();
    let mut b = Builder::new();
    xdm::rt::copy_node(&mut b, doc.root_ref());
    let copy = b.finish();
    assert_eq!(copy.node_count(), doc.node_count());
    assert_eq!(serialize_xml(&copy.root(), &SerializationParams { omit_xml_declaration: true, ..SerializationParams::default() }), text);
    let out = transform("1.0", "<xsl:output omit-xml-declaration='yes'/>", "<xsl:copy-of select='.'/>", Some(&text)).unwrap();
    assert_eq!(out, text, "xsl:copy-of, serialized");
}

#[test]
fn the_other_copies_a_million_deep() {
    let text = nested(DEEP);
    let src = Some(text.as_str());
    let v = |copy: &str| transform("3.0", "", &format!("<xsl:variable name='v'>{copy}</xsl:variable><out><xsl:value-of select='count($v//a)'/></out>"), src).unwrap();
    assert!(v("<xsl:copy-of select='/'/>").ends_with(&format!("<out>{DEEP}</out>")));
    assert!(v("<xsl:copy-of select='/*' copy-namespaces='no'/>").ends_with(&format!("<out>{DEEP}</out>")));
    assert_eq!(value_of("1.0", "<xsl:strip-space elements='*'/>", "count(//a)", Some(&nested_with(DEEP, " "))), DEEP.to_string(), "the strip's copy");
    assert_eq!(value_of("1.0", "<xsl:strip-space elements='*'/>", "string-length(string(/))", Some(&nested_with(DEEP, " "))), "0", "the whitespace stripped");
    assert_eq!(value_of("3.0", "", "string-length(serialize(/))", src), (DEEP * 7 + 1).to_string(), "fn:serialize");
    let frag = format!("count(parse-xml-fragment(concat(string-join((1 to {DEEP}) ! '&lt;a&gt;', ''), 'x', string-join((1 to {DEEP}) ! '&lt;/a&gt;', '')))//a)");
    assert_eq!(value_of("3.0", "", &frag, None), DEEP.to_string(), "fn:parse-xml-fragment");
}

#[test]
fn deep_equal_a_million_deep() {
    let (p, q) = (Document::parse(&nested(DEEP)).unwrap(), Document::parse(&nested(DEEP)).unwrap());
    assert!(weft_xpath_ir::funcs::nodes_deep_equal(p.root_ref(), q.root_ref()).unwrap());
    let r = Document::parse(&nested_with(DEEP, "y")).unwrap();
    assert!(!weft_xpath_ir::funcs::nodes_deep_equal(p.root_ref(), r.root_ref()).unwrap(), "the innermost text differs");
    let s = Document::parse(&nested_with(DEEP, "<b/>x")).unwrap();
    assert!(!weft_xpath_ir::funcs::nodes_deep_equal(p.root_ref(), s.root_ref()).unwrap(), "the innermost content differs in length");
    assert_eq!(value_of("2.0", "", "deep-equal(/, /)", Some(&nested(DEEP))), "true");
}

#[test]
fn the_accumulators_a_million_deep() {
    let acc = "<xsl:accumulator name='d' initial-value='0' as='xs:integer' xmlns:xs='http://www.w3.org/2001/XMLSchema'><xsl:accumulator-rule match='a' select='$value + 1'/><xsl:accumulator-rule match='a' phase='end' select='$value + 1'/></xsl:accumulator><xsl:mode use-accumulators='#all'/>";
    assert_eq!(value_of("3.0", acc, "accumulator-after('d')", Some(&nested(DEEP))), (2 * DEEP).to_string(), "each a's start and end");
    assert_eq!(value_of("3.0", acc, "(//text())[1]/accumulator-before('d')", Some(&nested(DEEP))), DEEP.to_string(), "the text after every start, before any end");
}

#[test]
fn xml_to_json_a_million_deep() {
    let fn_ = "http://www.w3.org/2005/xpath-functions";
    let mut s = format!("<array xmlns='{fn_}'>");
    for _ in 1..DEEP {
        s.push_str("<array>");
    }
    s.push_str("<number>1</number>");
    for _ in 0..DEEP {
        s.push_str("</array>");
    }
    let json = value_of("3.0", "", "xml-to-json(/)", Some(&s));
    assert!(json == format!("{}1{}", "[".repeat(DEEP), "]".repeat(DEEP)), "{} bytes", json.len());
    // the check's order: a map's duplicate key deep inside, found
    let dup = format!("<map xmlns='{fn_}'>{}<map key='k'><map key='d'/><null key='d'/></map>{}</map>", "<map key='k'>".repeat(1000), "</map>".repeat(1000));
    let e = transform("3.0", "", "<out><xsl:value-of select='xml-to-json(/)'/></out>", Some(&dup)).unwrap_err();
    assert_eq!(e.code, "FOJS0006");
}
