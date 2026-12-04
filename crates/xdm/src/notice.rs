//! The causes of a wrong answer only a run can meet (cl plan-0727, decision
//! 1247), a bit each, and the thread's word of those met. A site sets its bit
//! and goes on: nothing is formatted, allocated or returned, and an answer is
//! the same with the bit set. The host reads the word when the run ends.

use std::cell::Cell;

/// One cause: its bit, its name, the section it departs from, what is done,
/// and the names by which a stylesheet's text shows the construct (for where
/// the notice points).
pub struct Cause {
    pub bit: u64,
    pub id: &'static str,
    pub spec: &'static str,
    pub what: &'static str,
    pub shown_by: &'static [&'static str],
}

macro_rules! causes {
    ($($n:expr, $name:ident, $id:literal, $spec:literal, $what:literal, $shown:expr;)*) => {
        $(#[doc = $what] pub const $name: u64 = 1 << $n;)*
        /// Every cause.
        pub static CAUSES: &[Cause] = &[$(Cause { bit: $name, id: $id, spec: $spec, what: $what, shown_by: $shown }),*];
    };
}

causes! {
    4, NORMALIZATION_FORM, "normalization-form", "Serialization 3.1 §5.1.9", "a normalization-form was asked for and the text was written without it", &["normalization-form"];
    5, ITEMS_AS_TREE, "items-as-tree", "Serialization 3.1 §9", "a json or adaptive result was made as a tree and written as XML", &["method"];
    6, HTML5_PREFIXES, "html5-prefixes", "Serialization 3.1 §6", "a prefixed element of XHTML, SVG or MathML was written with its prefix under HTML 5", &["xsl:output", "xsl:result-document"];
    7, DOCTYPE_QUOTE, "doctype-quote", "Serialization 3.1 §5.1.7", "a system identifier that holds a quotation mark was written in quotation marks", &["doctype-system"];
    9, FRAGMENT, "uri-fragment", "XSLT 3.0 §20.1", "the fragment identifier of a document's URI was ignored", &["document(", "xsl:source-document"];
    10, BASE_OF_NAMESPACE, "namespace-node-base-uri", "F&O 3.1 §2.5", "fn:base-uri of a namespace node answered its parent's", &["base-uri("];
    13, GROUPING_KEY_COLLATED, "collated-grouping-key", "XSLT 3.0 §14.2.2", "current-grouping-key() under composite=\"yes\" was the collation's key, not the value", &["composite"];
    14, BREAK_IN_TRY, "break-in-try", "XSLT 3.0 §7.2", "what an xsl:try wrote before an xsl:break was lost", &["xsl:break"];
    15, ARRAY_SKIPPED, "array-skipped", "XSLT 3.0 §6.7.5", "an array given to xsl:apply-templates was skipped whole, not member by member", &[];
}

thread_local! {
    static MET: Cell<u64> = const { Cell::new(0) };
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// CAUSE (its bit) was met. Out of line: the code around a site is laid
/// out as it is without it.
#[cold]
#[inline(never)]
pub fn met(cause: u64) {
    MET.with(|m| m.set(m.get() | cause));
}

/// The causes met since the last call, the word cleared.
pub fn take() -> u64 {
    MET.with(|m| m.replace(0))
}

/// A run begins: the word is its own. What an outer run had met is answered,
/// for [`end`] to put back; what was met between runs is no run's.
pub fn begin() -> u64 {
    let outer = take();
    if DEPTH.with(|d| d.replace(d.get() + 1)) > 0 {
        outer
    } else {
        0
    }
}

/// The run has ended: what it met, OUTER's word put back.
pub fn end(outer: u64) -> u64 {
    let mine = take();
    met(outer);
    DEPTH.with(|d| d.set(d.get() - 1));
    mine
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each cause has a bit and a name of its own.
    #[test]
    fn causes_are_distinct() {
        let mut bits = 0u64;
        for (i, c) in CAUSES.iter().enumerate() {
            assert_eq!(c.bit.count_ones(), 1, "{}", c.id);
            assert_eq!(bits & c.bit, 0, "{}", c.id);
            bits |= c.bit;
            assert!(CAUSES[..i].iter().all(|o| o.id != c.id), "{}", c.id);
            assert!(c.spec.contains('\u{a7}'), "{}", c.id);
        }
    }

    /// A run inside another leaves the outer one's word as it was, and what
    /// was met before a run is not the run's.
    #[test]
    fn runs_keep_their_own() {
        met(FRAGMENT);
        let a = begin();
        met(DOCTYPE_QUOTE);
        let b = begin();
        met(FRAGMENT);
        assert_eq!(end(b), FRAGMENT);
        assert_eq!(end(a), DOCTYPE_QUOTE);
        assert_eq!(take(), 0);
    }

    #[test]
    fn a_word_is_taken_once() {
        take();
        met(DOCTYPE_QUOTE);
        met(DOCTYPE_QUOTE);
        met(FRAGMENT);
        assert_eq!(take(), DOCTYPE_QUOTE | FRAGMENT);
        assert_eq!(take(), 0);
    }
}
