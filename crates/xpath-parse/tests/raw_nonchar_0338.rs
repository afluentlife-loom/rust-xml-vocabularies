//! cl plan-0338 (David's decision 540, cl plan-0335's R3): parse_in asks
//! what the CL engine's XPath doors ask before they parse
//! (FN::REFUSE-RAW-XPATH-NON-CHAR, cl plan-0246): a raw character not a
//! Char of the generation's version is XPST0003 before anything is lexed —
//! U+0000, U+FFFE, U+FFFF under both, a C0 control under 3.1 (this parser
//! has no XML 1.1 binding: 3.1's Char is XML 1.0's), while 4.0, whose Char
//! is XML 1.1's, and every C1 control stand (decision 497). The
//! expectations are the CL engine's at cl fa565a59 (cl
//! plan-0338/s1-cl-cells.txt, its 3.1/none and 4.0/none columns).
use weft_xpath_parse::{parse_in, Generation};

const CELL_CHARS: &[u32] = &[0x41, 0x0, 0x1, 0xB, 0x1F, 0x7F, 0x80, 0x85, 0x9F, 0x2028, 0xFDD0, 0xFFFE, 0xFFFF, 0x1FFFE];

fn refused_by_the_cl_doors(cp: u32, gen: Generation) -> bool {
    matches!(cp, 0x0 | 0xFFFE | 0xFFFF) || (gen == Generation::Xpath31 && matches!(cp, 0x1..=0x8 | 0xB..=0xC | 0xE..=0x1F))
}

#[test]
fn parse_in_refuses_what_the_cl_xpath_doors_refuse() {
    let mut wrong = Vec::new();
    for door in ["\"a@b\"", "'a@b'", "(:a@b:) 1"] {
        for &cp in CELL_CHARS {
            let text = door.replacen('@', &char::from_u32(cp).unwrap().to_string(), 1);
            for gen in [Generation::Xpath31, Generation::Xpath40] {
                let got = parse_in(&text, gen).err().map(|e| e.code);
                let want = refused_by_the_cl_doors(cp, gen).then(|| "XPST0003".to_string());
                if got != want {
                    wrong.push(format!("{door} U+{cp:04X} {gen:?}: {got:?}, the CL doors {want:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
