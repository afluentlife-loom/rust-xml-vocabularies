//! cl plan-0355 (decision 581): a module that declares `xquery version
//! "4.0"' is read under 4.0's character rules whatever the host's
//! generation, as the CL reader's PARSE-XQUERY binds the declared generation
//! before REFUSE-RAW-NON-CHAR and CHAR-REFERENCE-CHAR ask it — a raw C1
//! control refused (XQuery 4.0 Extra-grammatical Constraints, `It is
//! RECOMMENDED that implementations should follow the XML 1.1 rules', the
//! RECOMMENDED taken), and a reference to a C0 control admitted (XDM 4.0
//! `Implementations are now required to accept all characters allowed by
//! XML 1.1'). Under 3.1 with the 1.0 binding both stay as they were. Each
//! cell's outcome is the CL reader's (plan-0355/s1-oracle-raw.tsv).

use weft_xquery_parser::peg::Mode;
use weft_xquery_parser::{read, ReadOptions};

/// TEXT read in XQuery mode with the 1.0 binding and host generation V40:
/// Ok, or the reader's error code.
fn code(text: &str, v40: bool) -> Result<(), String> {
    read(text, ReadOptions { mode: Mode::XQuery, xml11: false, v40, update: false }).map(|_| ()).map_err(|e| e.code)
}

#[test]
fn a_declared_4_0_refuses_a_raw_c1_control() {
    for c in ['\u{7F}', '\u{80}', '\u{9F}'] {
        for body in [format!("\"a{c}b\""), format!("(: a{c}b :) 1"), format!("<e>a{c}b</e>"), format!("<e x=\"a{c}b\"/>")] {
            assert_eq!(code(&format!("xquery version \"4.0\"; {body}"), false), Err("XPST0003".into()), "{body:?}");
            assert_eq!(code(&format!("xquery version \"4.0\" encoding \"utf-8\"; {body}"), false), Err("XPST0003".into()), "{body:?}");
        }
    }
}

#[test]
fn a_declared_4_0_admits_a_reference_to_a_c0_control() {
    assert_eq!(code("xquery version \"4.0\"; \"a&#x1;b\"", false), Ok(()));
    assert_eq!(code("\"a&#x1;b\"", true), Ok(()));
}

#[test]
fn under_3_1_the_c1_control_reads_and_the_c0_reference_is_refused() {
    for prolog in ["", "xquery version \"3.1\"; "] {
        assert_eq!(code(&format!("{prolog}\"a\u{80}b\""), false), Ok(()));
        assert_eq!(code(&format!("{prolog}\"a&#x1;b\""), false), Err("XQST0090".into()));
    }
    assert_eq!(code("xquery version \"4.0\"; \"a\u{85}b\"", false), Ok(()));
}
