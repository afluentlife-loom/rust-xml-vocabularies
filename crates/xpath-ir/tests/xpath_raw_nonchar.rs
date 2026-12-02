//! cl plan-0338 (David's decisions 540 and 541; cl plan-0335's R3 and R4).
//! 540: this reader's XPath mode refuses what the CL engine's XPath doors
//! refuse (FN::REFUSE-RAW-XPATH-NON-CHAR, cl plan-0246): a raw character
//! not a Char of the version in use — U+0000, U+FFFE, U+FFFF always, a C0
//! control under 3.1 with the 1.0 binding or none — is XPST0003 before the
//! grammar reads; what the version's Char admits stands (decision 497). 541:
//! a library module fn:load-xquery-module reads under the 4.0 door is read
//! by the 4.0 rules, as the CL engine reads every module under the
//! generation in force. The expectations are the CL engine's own answers at
//! cl fa565a59 (cl plan-0338/s1-cl-cells.txt).
use weft_xpath_ir::parse::parity::library_module_members;
use weft_xpath_ir::parse::peg::Mode;
use weft_xpath_ir::parse::{read, ReadOptions};
use weft_xpath_ir::xquery::evaluate_text_message_with;

/// The codepoints the CL XPath doors refuse under 3.1 with the 1.0
/// binding or none (XML 1.0's Char's complement), and under the 1.1
/// binding (XML 1.1's), as inclusive ranges.
const CHAR10_NOT: &[(u32, u32)] = &[(0, 0x8), (0xB, 0xC), (0xE, 0x1F), (0xFFFE, 0xFFFF)];
const CHAR11_NOT: &[(u32, u32)] = &[(0, 0), (0xFFFE, 0xFFFF)];
const CELL_CHARS: &[u32] = &[0x41, 0x0, 0x1, 0xB, 0x1F, 0x7F, 0x80, 0x85, 0x9F, 0x2028, 0xFDD0, 0xFFFE, 0xFFFF, 0x1FFFE];

fn refused(ranges: &[(u32, u32)], cp: u32) -> bool {
    ranges.iter().any(|&(a, b)| (a..=b).contains(&cp))
}

fn with(door: &str, cp: u32) -> String {
    door.replacen('@', &char::from_u32(cp).unwrap().to_string(), 1)
}

#[test]
fn every_xpath_door_refuses_what_the_cl_xpath_doors_refuse() {
    let mut wrong = Vec::new();
    for door in ["\"a@b\"", "'a@b'", "(:a@b:) 1"] {
        for &cp in CELL_CHARS {
            for (xv, xml11, not) in [("1.0", false, CHAR10_NOT), ("1.1", true, CHAR11_NOT), ("none", false, CHAR10_NOT)] {
                let got = read(&with(door, cp), ReadOptions { mode: Mode::XPath, xml11, v40: false, update: false }).err().map(|e| e.code);
                let want = refused(not, cp).then(|| "XPST0003".to_string());
                if got != want {
                    wrong.push(format!("{door} U+{cp:04X} 3.1/{xv}: {got:?}, the CL doors {want:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_non_char_anywhere_in_xpath_text_is_refused_before_the_grammar() {
    // the scan is the text's, not a literal's: where the grammar would
    // refuse too, the refusal is the scan's (its offset and its word)
    let e = read("1 +\u{0} 2", ReadOptions { mode: Mode::XPath, xml11: false, v40: false, update: false }).unwrap_err();
    assert_eq!(e.code, "XPST0003");
    assert!(e.message.contains("U+0000"), "{}", e.message);
}

const LIBRARY: &str = "module namespace m = \"urn:m\"; declare variable $m:v := \"a@b\";";

#[test]
fn a_library_read_under_the_4_0_rules_refuses_a_raw_c1_control() {
    let refusal = |cp: u32, v40: bool| library_module_members(&with(LIBRARY, cp), false, v40).into_iter().find(|(k, _)| k == "refused").map(|(_, v)| v.as_str().unwrap_or("?").to_string());
    for cp in [0x7F, 0x80, 0x9F] {
        assert_eq!(refusal(cp, true), Some("XPST0003".into()), "U+{cp:04X} under 4.0");
        assert_eq!(refusal(cp, false), None, "U+{cp:04X} under 3.1");
    }
    assert_eq!(refusal(0x85, true), None);
}

#[test]
fn fn_load_xquery_module_under_the_4_0_door_reads_its_library_by_the_4_0_rules() {
    let load = "map:size(load-xquery-module('urn:m')?variables)";
    let lib = with(LIBRARY, 0x80);
    let modules = [("urn:m", "m.xq", lib.as_str())];
    let got = evaluate_text_message_with(load, &modules, true);
    assert!(matches!(&got, Err(e) if e.starts_with("FOQM0003") && e.contains("XPST0003")), "{got:?}");
    assert_eq!(evaluate_text_message_with(load, &modules, false), Ok("1".into()));
    let lib = with(LIBRARY, 0x85);
    assert_eq!(evaluate_text_message_with(load, &[("urn:m", "m.xq", lib.as_str())], true), Ok("1".into()));
}
