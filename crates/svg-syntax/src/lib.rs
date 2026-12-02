//! SVG 1.1 (Second Edition)'s micro-syntaxes, the scene target's geometry
//! (cl plan-0239, decision 403; xforms/data/scene-delta.rnc: "GEOMETRY is
//! SVG 1.1's micro-syntaxes (path data, transform lists, lengths, colours)
//! in the SVG namespace's own attribute spelling").
//!
//! - [`path`]: path data (§8.3), read by [`path_grammar`], the parser
//!   GENERATED from §8.3.9's BNF by the CL tree's tools/svg-path-grammar.lisp
//!   (do not edit it), on the runtime in [`cst`]; the error rule is F.5's,
//!   the segments up to the error kept;
//! - [`transform`]: transform lists (§7.6), by hand from §7.6's BNF;
//! - [`length`]: numbers, lengths and percentages (§4.2), the attribute
//!   form and the style-sheet form;
//! - [`color`]: colours (§4.2, §4.4's keywords) and paint (§11.2);
//! - [`style`]: the `style' attribute's declarations (§6.12) for the
//!   properties the scene uses, and `class' (§6.11).
//!
//! Every hand-written parser takes a whole attribute (or property) value and
//! returns the typed value or a [`SyntaxError`] with the offset where the
//! value stopped matching: SVG 1.1 F.2 makes "an attribute or property value
//! which is not permissible according to this specification" an error of
//! the element, and what to render is the caller's. Path data is the
//! exception F.2 itself names, so [`path::parse_path`] returns what it read.
//!
//! THE READINGS (cl plan-0244, decisions 424 and 425; cl plan-0247,
//! decision 443). Where browsers accept a form SVG 1.1's grammars refuse,
//! the parsers READ it by default and
//! REPORT it: the value comes back as a [`Read`], the typed value with a
//! [`Warning`] for each [`Reading`] taken, at its offset. Each `parse_*` has
//! a `parse_*_with` twin taking `strict_readings`, named for the CL engine's
//! *STRICT-READINGS* ("T: every such reading is refused"): true, and every
//! reading is refused as SVG 1.1 refuses it, the error and its offset what
//! they were before the readings existed. A value SVG 1.1 reads is read the
//! same in both modes, with no warning. Six of the readings are SVG 2's
//! relaxations of 1.1 and say so (the sixth, a paint keyword's case in an
//! attribute, cl plan-0247's, decision 443); two are not, and say that.
//!
//! A NON-FINITE NUMBER (decisions 427, 442) is an error wherever it is
//! written, in both modes: path data's at the segment that holds it
//! ([`path`]), every other value's at the number ([`SyntaxError`], expected
//! "a finite number"; a style sheet's declaration so refused is ignored by
//! CSS's rule, [`style`]).
//!
//! The spec text quoted here is the CL tree's specs/: svg11-rec2e.xml (SVG
//! 1.1 Second Edition), svg2-cr20261006.xml (SVG 2, Candidate
//! Recommendation 6 October 2026) and css-transforms-1-cr20190214.xml (CSS
//! Transforms Module Level 1, Candidate Recommendation 14 February 2019).

pub mod color;
pub mod cst;
pub mod length;
pub mod path;
pub mod path_grammar;
pub mod style;
pub mod transform;

mod lexical;

pub use color::{parse_color, parse_color_with, parse_paint, parse_paint_with, Color, Paint};
pub use length::{
    parse_coordinates, parse_coordinates_with, parse_length, parse_length_with, parse_number, parse_number_with, Length,
    Unit,
};
pub use path::{parse_path, PathData, Segment};
pub use style::{parse_class, parse_style, parse_style_with, Declaration, Property, Style};
pub use transform::{parse_transform_list, parse_transform_list_with, Transform};

/// Where a value stopped matching its grammar: the byte offset into the
/// value, and what was expected there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    pub offset: usize,
    pub expected: &'static str,
}

impl std::fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "expected {} at offset {}", self.expected, self.offset)
    }
}

impl std::error::Error for SyntaxError {}

/// A reading beyond SVG 1.1's grammars, taken by default and refused under
/// `strict_readings` (decisions 424, 425).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// White space before or after an attribute value (`fill=" red"`). SVG
    /// 2 §4.2 parses a presentation attribute by CSS's parse: "Return the
    /// result of parsing value with grammar.", which reads past white space
    /// around a value; SVG 1.1's grammars have none there.
    WhiteSpaceAroundValue,
    /// No comma or white space between two transforms
    /// (`translate(1)scale(2)`). NOT SVG 2's: SVG 2 §8.5 defines the
    /// attribute "as defined in [css-transforms-1]", whose §7.2 still
    /// writes "transform | transform comma-wsp transforms"; read because
    /// browsers read it (decision 424).
    NoSeparatorBetweenTransforms,
    /// No comma or white space between a transform's numbers
    /// (`translate(10-20)`). CSS Transforms 1 §7.2, SVG 2's transform
    /// attribute: ""translate" wsp* "(" wsp* number ( comma-wsp? number )?
    /// wsp* ")"" — "Note: The syntax reflects implemented behavior in user
    /// agents and differs from the syntax defined by SVG 1.1."
    NoSeparatorBetweenNumbers,
    /// A decimal point with no digit after it in an attribute number (`5.`,
    /// `1.e3`). SVG 2 §9.3.9: "SVG 2 harmonizes number parsing with CSS
    /// [css-syntax-3], disallowing the relaxed grammar for numbers. However,
    /// user agents may continue to accept numbers with trailing decimal
    /// points when parsing is unambiguous."
    TrailingDecimalPoint,
    /// A non-integer rgb() percentage (`rgb(50.5%,0%,0%)`). SVG 2: "For any
    /// <color> value, all color syntaxes defined in CSS Color Module Level 3
    /// must be supported", whose percentages are CSS numbers.
    NonIntegerPercentage,
    /// A unit not in lower case in an attribute (`10PX`). SVG 2 §4.2's
    /// requirement "Consider relaxing case sensitivity of presentation
    /// attribute values.", resolved "We will make property values case
    /// insensitivity."
    UpperCaseUnit,
    /// A unitless non-zero length for a CSS2 property in a style sheet
    /// (`font-size:22`), read as px (decision 425). NOT SVG 2's: its §4.2
    /// admits a unitless number in the presentation ATTRIBUTE only — "The
    /// insertion of the <number> symbols allows for unitless length and
    /// angles to be used in presentation attribute while disallowing them in
    /// corresponding property values."
    UnitlessCss2Length,
    /// A paint keyword not in its own case in an attribute (`fill="None"`,
    /// `CurrentColor`, `INHERIT`; decision 443), or the paint server's
    /// `url(' (`fill="URL(#g)"`, read as `url(#g)'; decision 464, which
    /// gives it `inherit''s reading). SVG 1.1 matches `none',
    /// `currentColor', `inherit' and `url(' in an attribute exactly (§6.7: only
    /// a style sheet is "more lenient with regard to case sensitivity");
    /// its colour keywords it already matches "case insensitively", so
    /// they take no reading. SVG 2 §4.2: "Consider relaxing case
    /// sensitivity of presentation attribute values.", resolved "We will
    /// make property values case insensitivity.", to "align presentation
    /// attribute syntax parsing with parsing of the corresponding CSS
    /// property."
    PaintKeywordCase,
}

/// One reading taken: which, and the byte offset in the value where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Warning {
    pub offset: usize,
    pub reading: Reading,
}

/// A value read, and the readings taken to read it, in the order taken.
#[derive(Clone, Debug, PartialEq)]
pub struct Read<T> {
    pub value: T,
    pub warnings: Vec<Warning>,
}
