//! Normalization Form C (UAX #15) over the emitted tables.
//!
//! Every expectation is the ENGINE's own answer — `sb-unicode:normalize-string`
//! with `:nfc`, asked of each input in the image on 2026-09-23 — because
//! that is the oracle the ratchet compares against. The cases are chosen
//! one per step of the algorithm, and the two that can only fail if a
//! step is missing (the singleton and the exclusion) are the reason the
//! table is derived rather than transcribed.

use weft_xdm::unicode::nfc;

fn from_codes(codes: &[u32]) -> String {
    codes.iter().filter_map(|c| char::from_u32(*c)).collect()
}

fn codes(text: &str) -> Vec<u32> {
    text.chars().map(|c| c as u32).collect()
}

fn check(name: &str, input: &[u32], expected: &[u32]) {
    let got = nfc(&from_codes(input));
    assert_eq!(codes(&got), expected, "{name}");
}

#[test]
fn composition_of_a_decomposed_character() {
    check("decomposed a-ring", &[0x61, 0x30A], &[0xE5]);
    check("composed a-ring is its own normal form", &[0xE5], &[0xE5]);
    check("ascii is its own normal form", &[0x61, 0x62, 0x63], &[0x61, 0x62, 0x63]);
}

#[test]
fn a_singleton_decomposes_and_does_not_come_back() {
    // U+212B ANGSTROM SIGN is a canonical singleton for U+00C5. Only the
    // DECOMPOSITION step gets this right: composition alone would leave
    // the angstrom sign where it stood.
    check("angstrom singleton", &[0x212B], &[0xC5]);
}

#[test]
fn combining_marks_are_canonically_ordered() {
    // U+0307 is class 230, U+0323 is class 220: the lower class sorts
    // first, and neither composes with `q`.
    check("marks out of order", &[0x71, 0x307, 0x323], &[0x71, 0x323, 0x307]);
    // …and the order of the INPUT does not matter once they are sorted:
    // ogonek (202) then acute (230) composes the same either way.
    check("ogonek then acute", &[0x61, 0x328, 0x301], &[0x105, 0x301]);
    check("acute then ogonek", &[0x61, 0x301, 0x328], &[0x105, 0x301]);
}

#[test]
fn hangul_is_algorithmic() {
    check("L + V", &[0x1100, 0x1161], &[0xAC00]);
    check("L + V + T", &[0x1100, 0x1161, 0x11A8], &[0xAC01]);
}

#[test]
fn a_composition_exclusion_stays_decomposed() {
    // U+0958 DEVANAGARI LETTER QA decomposes to KA + NUKTA and is a
    // composition EXCLUSION: NFC leaves the pair apart, and the
    // precomposed character normalizes INTO the pair.
    check("the pair stays apart", &[0x915, 0x93C], &[0x915, 0x93C]);
    check("the precomposed form decomposes", &[0x958], &[0x915, 0x93C]);
}

#[test]
fn a_two_mark_sequence_composes_through() {
    // e + macron + acute is one character, U+1E17.
    check("e + macron + acute", &[0x65, 0x304, 0x301], &[0x1E17]);
}
