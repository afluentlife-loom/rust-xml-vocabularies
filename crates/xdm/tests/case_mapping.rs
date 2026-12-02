//! fn:upper-case / fn:lower-case (F&O 3.1 §5.4.7-8) over the tables the
//! emitter ASKS the engine for.
//!
//! Every expectation is the ENGINE's answer (CL-XML-VOCABULARIES/TEXT, which
//! delegates to SB-UNICODE), asked on 2026-09-23. A one-off differential then
//! compared the kernel with the engine over every code point and 20,000
//! strings drawn to exercise Final_Sigma: 1,132,064 cases, no difference;
//! disabling Final_Sigma made 2,427, asking Case_Ignorable before Cased 157.
//! These cells keep the claims that differential rested on.

use weft_xdm::unicode::{lower_case, upper_case};

fn s(codes: &[u32]) -> String {
    codes.iter().filter_map(|c| char::from_u32(*c)).collect()
}

#[test]
fn full_mappings_expand() {
    assert_eq!(upper_case("stra\u{DF}e"), "STRASSE", "ß is SS");
    assert_eq!(upper_case("\u{FB01}"), "FI", "the fi ligature");
    assert_eq!(lower_case("\u{130}"), s(&[0x69, 0x307]), "İ is i + combining dot");
    assert_eq!(upper_case("\u{10428}"), "\u{10400}", "astral: Deseret");
}

#[test]
fn final_sigma_reads_its_context() {
    assert_eq!(lower_case("\u{391}\u{3A3}"), "\u{3B1}\u{3C2}", "word-final: ς");
    assert_eq!(lower_case("\u{3A3}\u{391}"), "\u{3C3}\u{3B1}", "word-initial: σ");
    assert_eq!(lower_case("\u{3A3}"), "\u{3C3}", "alone: no cased letter before it");
    assert_eq!(lower_case("\u{391}\u{3A3}'\u{391}"), "\u{3B1}\u{3C3}'\u{3B1}", "a cased letter after it, across an apostrophe");
    assert_eq!(lower_case("\u{391}\u{3A3} x"), "\u{3B1}\u{3C2} x", "a space is not case-ignorable");
}

/// U+0345 is BOTH cased (Other_Lowercase) and case-ignorable (Mn). The
/// engine asks cased first, so it is the cased letter the sigma needs.
#[test]
fn cased_is_asked_before_case_ignorable() {
    assert_eq!(lower_case("\u{345}\u{3A3}"), "\u{345}\u{3C2}");
}

/// The engine's Unicode version, not the toolchain's: U+10D70 (Garay, new
/// in Unicode 16) has an uppercase in rustc 1.97's std and none in the
/// engine's tables. The kernel answers the engine's.
#[test]
fn the_unicode_version_is_the_engines() {
    assert_eq!(upper_case("\u{10D70}"), "\u{10D70}");
    assert_ne!("\u{10D70}".to_uppercase(), "\u{10D70}", "std knows it: the cell is not vacuous");
}
