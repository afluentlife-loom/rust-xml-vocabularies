//! F&O 4.0's fn:graphemes: a string split into its extended grapheme
//! clusters, UAX #29 (Unicode 15.1.0) — the CL engine's FN:|graphemes|
//! rule for rule (cl src/fn/fn40.lisp, %GRAPHEME-JOINS-P and
//! %GRAPHEME-NEXT-STATES), over the same three property tables
//! ([`crate::grapheme_data`], emitted from the engine's). cl plan-0346 G1.

use crate::grapheme_data::{Gcb, Incb, EXTENDED_PICTOGRAPHIC, GRAPHEME_CLUSTER_BREAK, INDIC_CONJUNCT_BREAK};

fn find<T: Copy>(table: &[(u32, u32, T)], cp: u32) -> Option<T> {
    let i = table.partition_point(|&(_, end, _)| end < cp);
    table.get(i).filter(|&&(start, _, _)| start <= cp).map(|&(_, _, c)| c)
}

fn gcb(c: char) -> Gcb {
    find(GRAPHEME_CLUSTER_BREAK, c as u32).unwrap_or(Gcb::Other)
}

fn pictographic(c: char) -> bool {
    let cp = c as u32;
    let i = EXTENDED_PICTOGRAPHIC.partition_point(|&(_, end)| end < cp);
    EXTENDED_PICTOGRAPHIC.get(i).is_some_and(|&(start, _)| start <= cp)
}

fn incb(c: char) -> Option<Incb> {
    find(INDIC_CONJUNCT_BREAK, c as u32)
}

/// GB11's state: the text so far ends Extended_Pictographic Extend* (Pict)
/// or that and a ZWJ (Zwj).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pict {
    No,
    Pict,
    Zwj,
}

/// GB9c's state: the text so far ends InCB=Consonant [Extend Linker]*
/// (Consonant) or that with at least one Linker (Linked).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Conjunct {
    No,
    Consonant,
    Linked,
}

/// Does UAX #29 put NO boundary between a character of class PREV and one
/// of class CUR? The rules in the annex's order, the first that applies
/// deciding; RI_RUN is the run of Regional_Indicators ending at PREV;
/// anything no rule joins is a boundary (GB999).
fn joins(prev: Gcb, cur: Gcb, pict_p: bool, ri_run: usize, pict: Pict, conjunct: Conjunct, incb: Option<Incb>) -> bool {
    use Gcb::*;
    match (prev, cur) {
        (Cr, Lf) => true,                                     // GB3
        (Control | Cr | Lf, _) => false,                      // GB4
        (_, Control | Cr | Lf) => false,                      // GB5
        (L, L | V | Lv | Lvt) => true,                        // GB6
        (Lv | V, V | T) => true,                              // GB7
        (Lvt | T, T) => true,                                 // GB8
        (_, Extend | Zwj | Spacingmark) => true,              // GB9, GB9a
        (Prepend, _) => true,                                 // GB9b
        _ if conjunct == Conjunct::Linked && incb == Some(Incb::Consonant) => true, // GB9c
        _ if pict == Pict::Zwj && pict_p => true,             // GB11
        (RegionalIndicator, RegionalIndicator) => ri_run % 2 == 1, // GB12, GB13
        _ => false,                                           // GB999
    }
}

/// S split into its extended grapheme clusters; a zero-length S gives none.
/// The deadline is read every [`crate::metered::STRIDE`] characters (cl
/// plan-0469, decision 752).
pub fn graphemes(s: &str) -> crate::error::XdmResult<Vec<&str>> {
    let mut out = Vec::new();
    let (mut start, mut prev) = (0, None);
    let (mut ri_run, mut pict, mut conjunct) = (0usize, Pict::No, Conjunct::No);
    for (k, (i, c)) in s.char_indices().enumerate() {
        if k % crate::metered::STRIDE == 0 {
            crate::metered::due_running(crate::metered::STRIDE, "fn:graphemes")?;
        }
        let (g, pict_p, ib) = (gcb(c), pictographic(c), incb(c));
        if let Some(p) = prev {
            if !joins(p, g, pict_p, ri_run, pict, conjunct, ib) {
                out.push(&s[start..i]);
                start = i;
            }
        }
        ri_run = if g == Gcb::RegionalIndicator { ri_run + 1 } else { 0 };
        prev = Some(g);
        pict = if pict_p {
            Pict::Pict
        } else {
            match (g, pict) {
                (Gcb::Extend, Pict::Pict) => Pict::Pict,
                (Gcb::Zwj, Pict::Pict) => Pict::Zwj,
                _ => Pict::No,
            }
        };
        conjunct = match ib {
            Some(Incb::Consonant) => Conjunct::Consonant,
            Some(Incb::Linker) if conjunct != Conjunct::No => Conjunct::Linked,
            Some(Incb::Linker) => Conjunct::No,
            Some(Incb::Extend) => conjunct,
            None => Conjunct::No,
        };
    }
    if !s.is_empty() {
        out.push(&s[start..]);
    }
    Ok(out)
}
