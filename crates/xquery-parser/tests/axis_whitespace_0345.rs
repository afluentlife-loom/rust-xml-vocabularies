//! cl plan-0345 (decision 553): whitespace or a comment may stand between
//! an axis name and `::' (XPath 3.1 §A.2.4.1 Default Whitespace Handling,
//! `::' a terminal of its own by XPath 3.1 §A.2.1 Terminal Symbols; XQuery
//! 3.1 §A.2.4.1 the same). The CL reader's AXIS-STEP named the axis by the
//! step node's text right-trimmed of `:' until cl plan-0345, and axis_step
//! with it, so `child :: a' was `unknown axis child ' (cl plan-0334 R2); it
//! names it by the node's first terminal now. Each cell reads as its
//! control in XPath mode under both generations and in XQuery.

use weft_xquery_parser::peg::Mode;
use weft_xquery_parser::{read, ReadOptions};

const CELLS: &[(&str, &str)] = &[
    ("child :: a", "child::a"),
    ("child ::a", "child::a"),
    ("child\n::\ta", "child::a"),
    ("b/attribute (: c :) :: y", "b/attribute::y"),
    ("a[1]/c/ancestor-or-self(: c :)::*", "a[1]/c/ancestor-or-self::*"),
    ("a[2]/preceding-sibling (: a (: b :) c :)::*", "a[2]/preceding-sibling::*"),
    ("a[child :: c]", "a[child::c]"),
];

#[test]
fn whitespace_before_the_axis_separator_reads_as_its_control() {
    for (mode, v40) in [(Mode::XPath, false), (Mode::XPath, true), (Mode::XQuery, false)] {
        let opts = ReadOptions { mode, xml11: false, v40, update: false };
        for (text, control) in CELLS {
            let want = read(control, opts).unwrap_or_else(|e| panic!("{control} ({mode:?}, v40 {v40}): {}", e.message));
            match read(text, opts) {
                Ok(got) => assert_eq!(got, want, "{text:?} ({mode:?}, v40 {v40})"),
                Err(e) => panic!("{text:?} ({mode:?}, v40 {v40}): {} {}", e.code, e.message),
            }
        }
    }
}

#[test]
fn a_split_separator_is_still_a_syntax_error() {
    let e = read("child : : a", ReadOptions { mode: Mode::XPath, xml11: false, v40: false, update: false }).unwrap_err();
    assert_eq!(e.code, "XPST0003");
}
