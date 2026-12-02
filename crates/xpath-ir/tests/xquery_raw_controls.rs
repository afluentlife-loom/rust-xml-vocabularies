//! cl plan-0335 (David's decision 532; cl plan-0320's R3): this reader takes
//! cl plan-0246's rule for raw characters in query text (decision 435). A
//! raw character of XQuery text must be a Char of the version in use and,
//! where the XML 1.1 rules apply (4.0, or the 1.1 binding), not a C0 or C1
//! control (XML 1.1 [2a] RestrictedChar), which XQuery writes as a
//! reference; else XPST0003, before the grammar reads. XPath text keeps
//! what its version's Char admits (decision 497). The expectations are the
//! CL engine's own answers at cl 2eace280 (FN::QUERY-TEXT-CHAR-P's table and
//! PARSE-XQUERY's at each door; cl plan-0335/s1-cl-cells.txt).
use weft_xpath_ir::json::Json;
use weft_xpath_ir::parse::notes::query_text_char;
use weft_xpath_ir::parse::parity::xquery_members;
use weft_xpath_ir::parse::peg::Mode;
use weft_xpath_ir::parse::{read, ReadOptions};
use weft_xpath_ir::xquery::{evaluate_text, evaluate_text_40};

/// The columns: language generation, xml-version binding (none is bound
/// as 1.0), and the codepoints FN::QUERY-TEXT-CHAR-P refuses there with
/// references (XQuery) and without (XPath), as inclusive ranges.
type Column = (&'static str, &'static str, &'static [(u32, u32)], &'static [(u32, u32)]);
const RULES10: &[(u32, u32)] = &[(0, 0x8), (0xB, 0xC), (0xE, 0x1F), (0xFFFE, 0xFFFF)];
const RULES11: &[(u32, u32)] = &[(0, 0x8), (0xB, 0xC), (0xE, 0x1F), (0x7F, 0x84), (0x86, 0x9F), (0xFFFE, 0xFFFF)];
const CHAR11: &[(u32, u32)] = &[(0, 0), (0xFFFE, 0xFFFF)];
const COLUMNS: &[Column] = &[
    ("3.1", "1.0", RULES10, RULES10),
    ("3.1", "1.1", RULES11, CHAR11),
    ("3.1", "none", RULES10, RULES10),
    ("4.0", "1.0", RULES11, CHAR11),
    ("4.0", "1.1", RULES11, CHAR11),
    ("4.0", "none", RULES11, CHAR11),
];

fn refused(ranges: &[(u32, u32)], cp: u32) -> bool {
    ranges.iter().any(|&(a, b)| (a..=b).contains(&cp))
}

fn options(mode: Mode, lv: &str, xv: &str) -> ReadOptions {
    ReadOptions { mode, xml11: xv == "1.1", v40: lv == "4.0", update: false }
}

/// U+0000-U+00A0 and the characters each door's cells name beyond them.
fn sweep() -> impl Iterator<Item = char> {
    (0..=0xA0u32).chain([0x2028, 0xFDD0, 0xFFFD, 0xFFFE, 0xFFFF, 0x1FFFE, 0x10FFFF]).filter_map(char::from_u32)
}

#[test]
fn the_owner_answers_as_query_text_char_p_in_every_column() {
    for &(lv, xv, refs, norefs) in COLUMNS {
        for c in sweep() {
            let cp = c as u32;
            assert_eq!(query_text_char(c, true, xv == "1.1", lv == "4.0"), !refused(refs, cp), "U+{cp:04X} with references, {lv}/{xv}");
            assert_eq!(query_text_char(c, false, xv == "1.1", lv == "4.0"), !refused(norefs, cp), "U+{cp:04X} without, {lv}/{xv}");
        }
    }
}

/// Each XQuery door of plan-0246's cells, `@' the raw character.
const XQUERY_DOORS: &[&str] = &["\"a@b\"", "'a@b'", "<e>a@b</e>", "<e a=\"a@b\"/>", "<e a='a@b'/>", "<e><![CDATA[a@b]]></e>", "<!--a@b-->", "<?pi a@b?>", "``[a@b]``", "(:a@b:) 1", "(# Q{urn:x}p a@b #) {1}"];
const CELL_CHARS: &[u32] = &[0x41, 0x0, 0x1, 0xB, 0x1F, 0x7F, 0x80, 0x85, 0x9F, 0x2028, 0xFDD0, 0xFFFE, 0xFFFF, 0x1FFFE];

fn with(door: &str, cp: u32) -> String {
    door.replacen('@', &char::from_u32(cp).unwrap().to_string(), 1)
}

#[test]
fn every_xquery_door_refuses_what_the_cl_reader_refuses() {
    let mut wrong = Vec::new();
    for door in XQUERY_DOORS {
        for &cp in CELL_CHARS {
            for &(lv, xv, refs, _) in COLUMNS {
                let got = read(&with(door, cp), options(Mode::XQuery, lv, xv)).err().map(|e| e.code);
                let want = refused(refs, cp).then(|| "XPST0003".to_string());
                if got != want {
                    wrong.push(format!("{door} U+{cp:04X} {lv}/{xv}: {got:?}, the CL reader {want:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn xpath_text_keeps_the_controls_its_char_admits() {
    // decision 497: no RestrictedChar clause in XPath, no references to
    // write a control with: a C1 control stands in every column, a C0
    // control wherever its version's Char admits it (the 1.1 binding, 4.0;
    // under 3.1 with 1.0 or none it is not a Char: cl plan-0338)
    for door in ["\"a@b\"", "'a@b'", "(:a@b:) 1"] {
        for cp in [0x1, 0x1F, 0x7F, 0x80, 0x9F] {
            for &(lv, xv, _, norefs) in COLUMNS {
                assert_eq!(read(&with(door, cp), options(Mode::XPath, lv, xv)).is_ok(), !refused(norefs, cp), "{door} U+{cp:04X} {lv}/{xv}");
            }
        }
    }
}

#[test]
fn the_4_0_door_reads_by_the_1_1_rules() {
    // evaluate_text_40, this port's one 4.0 XQuery door: a raw C1 control
    // is XPST0003 there and its value under 3.1 with no binding
    assert_eq!(evaluate_text_40("string-length(\"a\u{80}b\")"), Err("XPST0003".into()));
    assert_eq!(evaluate_text("string-length(\"a\u{80}b\")"), Ok("3".into()));
    assert_eq!(evaluate_text_40("string-length(\"a&#x80;b\")"), Ok("3".into()));
    assert_eq!(evaluate_text_40("string-length(\"a\u{85}b\")"), Ok("3".into()));
}

#[test]
fn the_xquery_run_reads_xml10_5ed_included_char_1_new_as_the_cl_reader() {
    // the row cl plan-0320 booked: raw U+007F in element content under the
    // 1.1 binding; its expectation is any-of(XPST0003, the element)
    let row = |version: &str| Json::Obj(vec![
        ("name".into(), Json::Str("XML10-5ed-Included-char-1-new".into())),
        ("expr".into(), Json::Str("<foo>\u{7f}</foo>".into())),
        ("dependencies".into(), Json::Obj(vec![("xml-version".into(), Json::Str(version.into()))])),
    ]);
    let doc = Json::Obj(vec![("environments".into(), Json::Obj(Vec::new()))]);
    let ir = |version: &str| {
        let members = xquery_members(&doc, &row(version)).expect("read");
        let mut text = String::new();
        members.iter().find(|(k, _)| k == "ir").unwrap().1.write(&mut text);
        text
    };
    assert_eq!(ir("1.1"), "{\"h\":\"static-error\",\"a\":[\"XPST0003\"]}");
    assert!(ir("1.0").starts_with("{\"h\":\"element\""));
}
