//! fn:normalize-unicode's FULLY-NORMALIZED (plan-0064 S1, cl plan-0057):
//! optional in F&O 3.1 §5.4.6 and in 4.0 spec:fn-40#func-normalize-unicode “fn:normalize-unicode”, supported by the CL
//! engine in both, and by the kernel since this plan (citations at
//! weft_xdm::unicode::Form::FullyNormalized).
//!
//! Every expectation is the ENGINE's answer: FN:|normalize-unicode| with
//! "FULLY-NORMALIZED" asked of each input in a cold image of cl fe8d5646
//! (tools/play-worktree.sh sbcl ex-fe8d, 2026-10-31; the probe and its
//! output in the plan's state, probes/fully-normalized.{lisp,out}). One
//! input per clause: a composing first character by combining class, by
//! being a composing second only (U+09BE, U+0CD5, U+0B3E, U+09D7, U+1B35:
//! class 0), and not composing (U+0FB5 and U+0FB7, class 0 and seconds
//! only of excluded composites — the two such characters in Unicode
//! 15.1.0; the Hangul jamo the decomposition table does not list).

use weft_xdm::unicode::{normalize, Form};

fn from_codes(codes: &[u32]) -> String {
    codes.iter().filter_map(|c| char::from_u32(*c)).collect()
}

fn codes(text: &str) -> Vec<u32> {
    text.chars().map(|c| c as u32).collect()
}

/// (input, the engine's answer), code points.
const ENGINE: &[(&[u32], &[u32])] = &[
    (&[0x62, 0x6C, 0x61, 0x68], &[0x62, 0x6C, 0x61, 0x68]), // cbcl-fn-normalize-unicode-001
    (&[0x9BE], &[0x20, 0x9BE]),                              // cbcl-fn-normalize-unicode-006
    (&[0x301, 0x61], &[0x20, 0x301, 0x61]),
    (&[0x65, 0x301], &[0xE9]),
    (&[0x338, 0x3D], &[0x20, 0x338, 0x3D]),
    (&[0x1161], &[0x1161]),
    (&[0xCD5], &[0x20, 0xCD5]),
    (&[0xF73], &[0xF71, 0xF72]),
    (&[], &[]),
    (&[0xF71, 0x61], &[0x20, 0xF71, 0x61]),
    (&[0x5B4], &[0x20, 0x5B4]),
    (&[0x41, 0x30A], &[0xC5]),
    (&[0x3099, 0x304B], &[0x20, 0x3099, 0x304B]),
    (&[0x1100, 0x1161], &[0xAC00]),
    (&[0x11A8], &[0x11A8]),
    (&[0x9D7], &[0x20, 0x9D7]),
    (&[0x334], &[0x20, 0x334]),
    (&[0x308, 0x301], &[0x20, 0x308, 0x301]),
    (&[0xB3E], &[0x20, 0xB3E]),
    (&[0x302, 0xE9], &[0x20, 0x302, 0xE9]),
    (&[0x20, 0x301], &[0x20, 0x301]),
    (&[0x1B35], &[0x20, 0x1B35]),
    (&[0x3B9, 0x301], &[0x3AF]),
    // class 0, and the second only of EXCLUDED composites (U+0F43 … U+0FAC
    // for U+0FB7, U+0F69 and U+0FB9 for U+0FB5, all twelve listed): not
    // composing
    (&[0xFB5], &[0xFB5]),
    (&[0xFB7, 0x61], &[0xFB7, 0x61]),
];

#[test]
fn the_engines_answers() {
    let wrong: Vec<String> = ENGINE
        .iter()
        .filter_map(|(input, want)| {
            let got = codes(&normalize(&from_codes(input), Form::FullyNormalized));
            (got != *want).then(|| format!("{input:X?}: engine {want:X?}, kernel {got:X?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{} of {} disagree:\n{}", wrong.len(), ENGINE.len(), wrong.join("\n"));
}

/// The runtime's door (rt::fn_normalize_unicode, the printer's): the form
/// trimmed and upper-cased as the engine reads it (" fully-normalized "
/// answered (32 2494) there), and no longer FOCH0003.
#[test]
fn the_runtime_door() {
    let s = weft_xdm::rt::string(&from_codes(&[0x9BE]));
    for form in ["FULLY-NORMALIZED", " fully-normalized "] {
        let got = weft_xdm::rt::fn_normalize_unicode(&s, form).unwrap_or_else(|e| panic!("{form:?}: {e:?}"));
        let got: Vec<String> = got.iter().map(|i| i.string_value().unwrap()).collect();
        assert_eq!(got, vec![from_codes(&[0x20, 0x9BE])], "{form:?}");
    }
    assert!(weft_xdm::rt::fn_normalize_unicode(&s, "NOT-A-FORM").is_err());
}
