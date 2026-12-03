//! A result serialized while it is made (cl plan-0699, serfn::InParts): the
//! text is the whole tree's, in parts, each given once what it is written
//! from is finished, and the tree is let go as it is written.

use weft_xpath_ir::serfn::{declared_params, serialize_document_checked, serialize_rebuilt, InParts, Params};
use xdm::builder::Builder;
use xdm::tree::QName;
use xdm::{Document, XdmResult};

#[global_allocator]
static METER: xdm::metered::Counting = xdm::metered::Counting;

fn params(pairs: &[(&str, &str)]) -> Params {
    let mut p = declared_params(&pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>()).unwrap();
    p.xslt = true;
    p
}

fn name(l: &str) -> QName {
    QName::new(None, None, l)
}

#[test]
fn the_whole_trees_text() {
    let documents = [
        "<a/>",
        "<a>t<b/>u<c><d>v</d></c><c x='1&lt;'/>w</a>",
        "<!--c--><?p q?><a xmlns='u' xmlns:p='v'><p:b p:c='&quot;'><d xmlns=''/></p:b><p:b/></a><!--d-->",
        "<html><head><meta http-equiv='Content-Type' content='x'/><title>t</title></head><body><br/><script>a&lt;b</script><p>é &#x2603;</p></body></html>",
        "<html xmlns='http://www.w3.org/1999/xhtml'><head/><body><br/><p/></body></html>",
        "<a><b>]]&gt;é&#x2603;</b><b>x</b></a>",
    ];
    let outputs: &[&[(&str, &str)]] = &[
        &[],
        &[("method", "html"), ("indent", "no")],
        &[("method", "html"), ("indent", "yes")],
        &[("method", "xhtml"), ("indent", "no"), ("html-version", "5.0")],
        &[("method", "text")],
        &[("encoding", "us-ascii"), ("cdata-section-elements", "Q{}b")],
        &[("omit-xml-declaration", "yes"), ("byte-order-mark", "yes")],
        &[("method", "html"), ("indent", "no"), ("doctype-system", "s"), ("doctype-public", "p")],
        &[("doctype-system", "s")],
        &[("indent", "yes")],
    ];
    for d in documents {
        let doc = Document::parse(d).unwrap();
        for o in outputs {
            let p = params(o);
            let (mut text, mut parts) = (String::new(), 0);
            serialize_rebuilt(&doc, &p, &mut |t| {
                text.push_str(t);
                parts += 1;
                Ok(())
            })
            .unwrap();
            assert_eq!(text, serialize_document_checked(&doc, &p).unwrap(), "{d} {o:?}");
            let streams = InParts::new(p, false, |_: &str| Ok(())).streams();
            assert_eq!(streams, !o.contains(&("indent", "yes")) && *o != [("doctype-system", "s")], "{o:?}");
            assert!(streams || parts == 1, "held, and given once: {o:?}");
        }
    }
}

#[test]
fn a_part_comes_once_it_is_finished() {
    let mut parts: Vec<String> = Vec::new();
    let mut sink = |t: &str| -> XdmResult<()> {
        parts.push(t.to_string());
        Ok(())
    };
    let mut w = InParts::new(params(&[("omit-xml-declaration", "yes")]), true, &mut sink);
    let mut b = Builder::new();
    b.start_element(name("r"));
    // an attribute may still come
    w.part(&mut b).unwrap();
    b.attribute(name("x"), "1");
    b.start_element(name("a"));
    b.text("one");
    // a text may go on
    w.part(&mut b).unwrap();
    b.text(" two");
    b.end_element();
    b.start_element(name("a"));
    b.start_element(name("c"));
    w.part(&mut b).unwrap();
    b.end_element();
    b.end_element();
    b.text("end");
    w.part(&mut b).unwrap();
    b.end_element();
    w.finish(b).unwrap();
    assert_eq!(parts, ["<r x=\"1\"><a>", "one two</a><a>", "<c/></a>", "end</r>"]);
}

#[test]
fn what_is_written_is_begun() {
    // an attribute after content is XTDE0410 though the content has gone
    let mut sink = |_: &str| -> XdmResult<()> { Ok(()) };
    let mut w = InParts::new(params(&[]), false, &mut sink);
    let mut b = Builder::new();
    b.start_element(name("r"));
    b.start_element(name("a"));
    b.end_element();
    w.part(&mut b).unwrap();
    b.attribute(name("late"), "1");
    b.end_element();
    assert_eq!(w.finish(b).unwrap_err().code, "XTDE0410");
}

#[test]
fn a_prefix_two_attributes_claim() {
    // the builder's repair at an element's end is made before its start tag
    // is written
    let make = |each: &mut dyn FnMut(&mut Builder)| {
        let mut b = Builder::new();
        b.start_element(name("r"));
        b.attribute(QName::new(Some("u"), Some("p"), "x"), "1");
        b.attribute(QName::new(Some("v"), Some("p"), "x"), "2");
        b.text("t");
        b.start_element(name("a"));
        b.end_element();
        each(&mut b);
        b.end_element();
        b
    };
    let mut text = String::new();
    let mut sink = |t: &str| -> XdmResult<()> {
        text.push_str(t);
        Ok(())
    };
    let mut w = InParts::new(params(&[]), false, &mut sink);
    let b = make(&mut |b| w.part(b).unwrap());
    w.finish(b).unwrap();
    assert_eq!(text, serialize_document_checked(&make(&mut |_| ()).finish(), &params(&[])).unwrap());
}

#[test]
fn the_result_is_let_go() {
    let held = |rows: usize| {
        let mut bytes = 0;
        let mut sink = |t: &str| -> XdmResult<()> {
            bytes += t.len();
            Ok(())
        };
        let mut w = InParts::new(params(&[]), false, &mut sink);
        let mut b = Builder::new();
        b.start_element(name("r"));
        let before = xdm::metered::live();
        for _ in 0..rows {
            b.start_element(name("row"));
            b.attribute(name("k"), "v");
            b.text("some text in each row");
            b.end_element();
            w.part(&mut b).unwrap();
        }
        let after = xdm::metered::live() - before;
        b.end_element();
        w.finish(b).unwrap();
        (after, bytes)
    };
    let ((few, _), (many, written)) = (held(100), held(20_000));
    assert!(written > 20_000 * 30);
    assert!(many <= few + 16_384, "{many} bytes held after 20,000 rows, {few} after 100");
}
