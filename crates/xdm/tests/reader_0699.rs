//! The chunk-fed reader (cl plan-0699): a document's bytes in chunks, cut at
//! every place, give the tree its whole text gives, and an event is
//! delivered once its markup is whole, not at the document's end.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use weft_xdm::reader::{parse_chunks, Events, Feed, Start};
use weft_xdm::{dtd, Document, XdmResult};

fn dump(d: &Rc<Document>) -> String {
    let r = d.root_ref();
    std::iter::once(r)
        .chain(r.descendants())
        .map(|n| {
            let attrs: Vec<_> = n.attributes().map(|a| (a.name().cloned(), a.value().map(str::to_string), a.attr_type())).collect();
            format!("{:?} {:?} {:?} {:?} {:?} {attrs:?}\n", n.kind(), n.name(), n.value(), n.entity_base(), n.namespace_declarations())
        })
        .collect()
}

/// BYTES at each single cut, and byte by byte: the tree of TEXT.
fn every_cut(bytes: &[u8], text: &str) {
    let whole = dump(&Document::parse_at(text, "/pins/d.xml").expect("well-formed"));
    for i in 0..=bytes.len() {
        let got = parse_chunks([&bytes[..i], &bytes[i..]], Some("/pins/d.xml"));
        assert_eq!(dump(&got.unwrap_or_else(|e| panic!("{text:?} cut at {i}: {e}"))), whole, "{text:?} cut at {i}");
    }
    assert_eq!(dump(&parse_chunks(bytes.chunks(1), Some("/pins/d.xml")).unwrap()), whole);
}

const DOCUMENTS: &[&str] = &[
    "<a/>",
    "<?xml version='1.0' encoding='UTF-8'?>\n<!-- a > b --><?p q > r?>\n<a x='1>2' y=\"'/>\"><b/>text &lt;&amp;&#10;é\u{1F600}<![CDATA[<c>]] >]]>tail<!--c--><?pi?></a>\n<!-- after -->\n",
    "<a>one\r\ntwo\rthree\r\r\n<b x='p\r\nq'/>\r</a>\r\n",
    "<a xmlns='u' xmlns:p='v'><p:b p:c='1' c='2'><d xmlns=''/></p:b></a>",
    "<!DOCTYPE a [<!ELEMENT a (b*)><!ATTLIST b id ID #IMPLIED k CDATA 'dflt' xmlns:q CDATA #FIXED 'w'><!-- ' ] > --><!ENTITY e 'x<b id=\"i\"/>y'><!ENTITY f '&e;&#38;e;'>]>\n<a>\n  <b/> <b id='z' k='&e2;'>&f;</b>\n</a>",
    "<!DOCTYPE a SYSTEM 'a.dtd' [<!ENTITY g SYSTEM 'g.ent'>]><a>1&g;2<c/></a>",
    "<!DOCTYPE a [<!ENTITY % broken><!ATTLIST a k CDATA 'v'>]><a/>",
];

#[test]
fn a_document_cut_anywhere() {
    let files = HashMap::from([(PathBuf::from("/pins/a.dtd"), "<!ENTITY h 'H'><!ATTLIST c t CDATA '&#9731;'>".to_string()), (PathBuf::from("/pins/g.ent"), "<d>in</d>&h;".to_string())]);
    dtd::with_supplied_files(files, || {
        for d in DOCUMENTS {
            let d = d.replace("&e2;", "e2");
            every_cut(d.as_bytes(), &d);
        }
    });
}

#[test]
fn an_entity_in_an_attributes_value() {
    // its quotation marks are data there (XML 1.0 §4.4.5), and markup's in
    // content; the value's other kind of quotation mark too
    let d = "<!DOCTYPE a [<!ENTITY q 'x \"y\" &#39;z&#39;'><!ENTITY r '&q;&q;'><!ENTITY m '<b c=\"&q;\"/>'>]><a p=\"1&q;2\" q='&r;' r=\"'&q;'\">&q;&m;\"&r;\"</a>";
    let t = Document::parse(d).unwrap();
    let a = t.root_ref().children().next().unwrap();
    let value = |n: weft_xdm::NodeRef<'_>, l: &str| n.attributes().find(|x| &*x.name().unwrap().local == l).unwrap().value().unwrap().to_string();
    let q = "x \"y\" 'z'";
    assert_eq!(value(a, "p"), format!("1{q}2"));
    assert_eq!(value(a, "q"), format!("{q}{q}"));
    assert_eq!(value(a, "r"), format!("'{q}'"));
    assert_eq!(value(a.children().nth(1).unwrap(), "c"), q);
    assert_eq!(a.string_value(), format!("{q}\"{q}{q}\""));
    every_cut(d.as_bytes(), d);
}

#[test]
fn the_encodings() {
    let text = "<a x='é'>\u{1F600} é\r\n</a>";
    let units: Vec<u16> = text.encode_utf16().collect();
    for (mark, bytes) in [([0xFE, 0xFF], units.iter().flat_map(|u| u.to_be_bytes()).collect::<Vec<u8>>()), ([0xFF, 0xFE], units.iter().flat_map(|u| u.to_le_bytes()).collect())] {
        every_cut(&[&mark[..], &bytes].concat(), text);
    }
    every_cut(&[&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat(), text);
    let latin = "<?xml version='1.0' encoding='ISO-8859-1'?><a>\u{e9}</a>";
    every_cut(&latin.chars().map(|c| c as u8).collect::<Vec<_>>(), latin);
}

#[test]
fn what_is_not_well_formed() {
    let bad: &[&[u8]] = &[b"", b"<a>", b"<a", b"<a></b>", b"<a/><", b"<a><!-- </a>", b"<a>&undeclared;</a>", b"<p:a/>", b"<a>\xff</a>", b"<a>\xc3", b"<1/>", b"<!DOCTYPE a [<!ENTITY e '&e;'>]><a>&e;</a>", b"<!DOCTYPE a SYSTEM 'unsupplied.dtd'><a/>"];
    for b in bad {
        let whole = std::str::from_utf8(b).ok().map(|t| Document::parse_at(t, "/pins/d.xml").map(|d| dump(&d)));
        for n in [1, 3, 1000] {
            let got = parse_chunks(b.chunks(n), Some("/pins/d.xml")).map(|d| dump(&d));
            match &whole {
                // an empty input is the empty document, as the whole parse has it
                Some(Ok(t)) => assert_eq!(got.as_ref().ok(), Some(t), "{}", String::from_utf8_lossy(b)),
                Some(Err(e)) => assert_eq!(got.err().map(|g| g.code), Some(e.code.clone()), "{}", String::from_utf8_lossy(b)),
                None => assert!(got.is_err(), "{}", String::from_utf8_lossy(b)),
            }
        }
    }
}

#[derive(Default)]
struct Log(Vec<String>);

impl Events for Log {
    fn start(&mut self, s: Start<'_>) -> XdmResult<()> {
        self.0.push(format!("<{}", s.name.lexical()));
        Ok(())
    }
    fn end(&mut self) -> XdmResult<()> {
        self.0.push(">".into());
        Ok(())
    }
    fn text(&mut self, t: &str) -> XdmResult<()> {
        self.0.push(t.into());
        Ok(())
    }
    fn comment(&mut self, t: &str, _: Option<Rc<str>>) -> XdmResult<()> {
        self.0.push(format!("!{t}"));
        Ok(())
    }
    fn pi(&mut self, t: &str, d: &str, _: Option<Rc<str>>) -> XdmResult<()> {
        self.0.push(format!("?{t} {d}"));
        Ok(())
    }
}

#[test]
fn an_event_comes_with_its_markup() {
    let mut f = Feed::new(Log::default(), None);
    // the encoding is looked for in the first 200 bytes
    f.push(format!("<a>{}<b/>", " ".repeat(200)).as_bytes()).unwrap();
    assert_eq!(f.events().0[2..], ["<b", ">"]);
    f.push(b"one").unwrap();
    f.push(b" tw").unwrap();
    assert_eq!(f.events().0.len(), 4, "a text node whose end has not come");
    f.push(b"o<![CDATA[ three]]>").unwrap();
    assert_eq!(f.events().0.len(), 4, "a text node goes on past a CDATA section");
    f.push(b"<c>").unwrap();
    assert_eq!(f.events().0[4..], ["one two three", "<c"]);
    f.push(b"</c></a>").unwrap();
    assert_eq!(f.finish().unwrap().0[6..], [">", ">"]);
}

#[test]
fn nothing_is_held_of_what_was_read() {
    // the reading's own memory, by the counting allocator
    let row = "<t v='1.01'><n>row</n><m>memo for a row, text enough to weigh</m></t>\n".repeat(64);
    let held = |rows: usize| {
        struct Nothing;
        impl Events for Nothing {
            fn start(&mut self, _: Start<'_>) -> XdmResult<()> {
                Ok(())
            }
            fn end(&mut self) -> XdmResult<()> {
                Ok(())
            }
            fn text(&mut self, _: &str) -> XdmResult<()> {
                Ok(())
            }
            fn comment(&mut self, _: &str, _: Option<Rc<str>>) -> XdmResult<()> {
                Ok(())
            }
            fn pi(&mut self, _: &str, _: &str, _: Option<Rc<str>>) -> XdmResult<()> {
                Ok(())
            }
        }
        let before = weft_xdm::metered::live();
        let mut f = Feed::new(Nothing, None);
        f.push(b"<account>").unwrap();
        for _ in 0..rows {
            f.push(row.as_bytes()).unwrap();
        }
        weft_xdm::metered::live() - before
    };
    let (few, many) = (held(4), held(400));
    assert!(few > 0, "the allocator counts");
    assert!(many <= few + 4096, "{many} bytes held after 400 chunks, {few} after 4");
}

#[global_allocator]
static METER: weft_xdm::metered::Counting = weft_xdm::metered::Counting;
