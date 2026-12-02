//! The kernel's CLDR number words as TSV, for the differential against the
//! CL engine (plan-0025 S3): every locale × every rule set × a spread of
//! numbers (locale, set, n, words or ERROR), then the rule-set choice
//! (CHOICE, lang, ordinal, detail, n, words), as the engine's own
//! RBNF-FORMAT and INT-WORDS-IN-LANGUAGE print them.
//!
//!   cargo run -q -p weft-xdm --example rbnf_table > rust.tsv

use weft_xdm::rbnf::{rbnf_format, words_in_language};
use weft_xdm::rbnf_data::LOCALES;

fn main() {
    let mut numbers: Vec<i128> = (0..=130).collect();
    numbers.extend([
        -1, -42, -1000, 199, 200, 201, 999, 1000, 1001, 1010, 1100, 1234, 1999, 2000, 2001, 2024, 10000, 10001, 12345, 21000, 99999, 100000, 100001, 123456,
        1000000, 1000001, 2000000, 1234567, 10000000, 1000000000, 1234567890, 1000000000000, 1000000000000000, 1000000000000000000, 1234567890123456789,
    ]);
    for (locale, sets) in LOCALES {
        for (name, _, _) in *sets {
            for &n in &numbers {
                let w = match rbnf_format(n, locale, name) {
                    Some(Ok(w)) => w,
                    _ => "ERROR".into(),
                };
                println!("{locale}\t{name}\t{n}\t{w}");
            }
        }
    }
    let langs = ["de", "fr", "it", "es", "ru", "sv", "en", "en-x-sc", "en-x-sov", "ru-x-som", "de-CH", "DE", "pt_PT", "zh-Hant", "nb", "xx", "fr-x-sof"];
    // (printed as the engine's ~a: NIL, T, or the string)
    let ords: [(&str, Option<&str>); 10] = [
        ("NIL", None), ("T", Some("")), ("-o", Some("-o")), ("-a", Some("-a")), ("-er", Some("-er")), ("-e", Some("-e")),
        ("%spellout-ordinal", Some("%spellout-ordinal")), ("%spellout-ordinal-masculine", Some("%spellout-ordinal-masculine")),
        ("%spellout-ordinal-feminine", Some("%spellout-ordinal-feminine")), ("%spellout-cardinal", Some("%spellout-cardinal")),
    ];
    let details: [(&str, Option<&str>); 5] = [("NIL", None), ("-o", Some("-o")), ("-a", Some("-a")), ("%spellout-cardinal-feminine", Some("%spellout-cardinal-feminine")), ("%spellout-ordinal-feminine", Some("%spellout-ordinal-feminine"))];
    for lang in langs {
        for (op, o) in ords {
            for (dp, d) in details {
                for n in [1i128, 2, 5, 20, 21, 101] {
                    let w = match words_in_language(n, "Ww", lang, o, d) {
                        Some(Ok(w)) => w,
                        Some(Err(_)) => "ERROR".into(),
                        None => "ENGLISH".into(),
                    };
                    println!("CHOICE\t{lang}\t{op}\t{dp}\t{n}\t{w}");
                }
            }
        }
    }
}
