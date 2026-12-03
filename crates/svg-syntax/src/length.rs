//! Numbers, lengths and percentages (SVG 1.1 §4.2). The copy gives two
//! spellings of each, and says why: "the specification of some types is
//! different for CSS property values in style sheets (in the ‘style’
//! attribute, ‘style’ element or an external style sheet) than it is for for
//! XML attribute values (including presentation attributes) ... For example,
//! scientific notation is allowed in attributes, including presentation
//! attributes, but not in style sheets."
//!
//! In an attribute: "length ::= number ("em" | "ex" | "px" | "in" | "cm" |
//! "mm" | "pt" | "pc" | "%")? The unit identifier, if present, must be in
//! lower case", and "number ::= integer ([Ee] integer)? | [+-]? [0-9]* "."
//! [0-9]+ ([Ee] integer)?" — so "5." and "1.e3", which path data reads, are
//! not attribute numbers.
//!
//! In a style sheet: "length ::= number (~"em" | ~"ex" | ~"px" | ~"in" |
//! ~"cm" | ~"mm" | ~"pt" | ~"pc")? ... The unit identifier may be in lower
//! (recommended) or upper case. For properties defined in CSS2 [CSS2], a
//! length unit identifier must be provided (for non-zero values). For
//! SVG-specific properties, the length unit identifier is optional", with
//! "number ::= integer | [+-]? [0-9]* "." [0-9]+" and "percentage ::=
//! number "%"".
//!
//! THE READINGS (decisions 424, 425; [`crate::Reading`]): by default an
//! attribute's value may have white space around it, a number "5." or
//! "1.e3", a unit in any case; a CSS2 property's unitless non-zero length in
//! a style sheet is read as px. Each is reported; with `strict_readings`
//! each is refused, as above.
//!
//! A number that is not finite ("1e400"; a 310-digit one in a style sheet)
//! is an error at the number, in both modes (decision 442).

use crate::lexical::Scan;
use crate::{Read, Reading, SyntaxError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// no unit: user units
    None,
    Em,
    Ex,
    Px,
    In,
    Cm,
    Mm,
    Pt,
    Pc,
    Percent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Length {
    pub value: f64,
    pub unit: Unit,
}

const UNITS: [(&str, Unit); 8] = [
    ("em", Unit::Em),
    ("ex", Unit::Ex),
    ("px", Unit::Px),
    ("in", Unit::In),
    ("cm", Unit::Cm),
    ("mm", Unit::Mm),
    ("pt", Unit::Pt),
    ("pc", Unit::Pc),
];

/// A unit identifier here (lower case, or any case when CI), or None.
fn unit(s: &mut Scan, ci: bool) -> Unit {
    for (name, u) in UNITS {
        if if ci { s.eat_ci(name) } else { s.eat_lit(name) } {
            return u;
        }
    }
    Unit::None
}

/// The attribute form of a length, at S: a unit in lower case, or by
/// default in any case ([`Reading::UpperCaseUnit`]).
pub(crate) fn attr_length(s: &mut Scan) -> Result<Length, SyntaxError> {
    let value = s.attr_number()?.ok_or_else(|| s.err("a number"))?;
    let at = s.pos;
    let unit = if s.eat(b'%') {
        Unit::Percent
    } else {
        match unit(s, false) {
            Unit::None => match unit(s, true) {
                Unit::None => Unit::None,
                u if s.read(Reading::UpperCaseUnit, at) => u,
                _ => {
                    s.pos = at;
                    Unit::None
                }
            },
            u => u,
        }
    };
    Ok(Length { value, unit })
}

/// Read a number in an attribute (§4.2, the attribute form), the readings
/// taken by default.
pub fn parse_number(value: &str) -> Result<Read<f64>, SyntaxError> {
    parse_number_with(value, false)
}

pub fn parse_number_with(value: &str, strict_readings: bool) -> Result<Read<f64>, SyntaxError> {
    let mut s = Scan::new(value, strict_readings);
    s.lead();
    let n = s.attr_number()?.ok_or_else(|| s.err("a number"))?;
    s.trail();
    s.end("the end of the number")?;
    Ok(s.finish(n))
}

/// Read a length (or coordinate) attribute (§4.2, the attribute form), the
/// readings taken by default.
pub fn parse_length(value: &str) -> Result<Read<Length>, SyntaxError> {
    parse_length_with(value, false)
}

pub fn parse_length_with(value: &str, strict_readings: bool) -> Result<Read<Length>, SyntaxError> {
    let mut s = Scan::new(value, strict_readings);
    s.lead();
    let l = attr_length(&mut s)?;
    s.trail();
    s.end("a unit (em ex px in cm mm pt pc %, lower case) or the end")?;
    Ok(s.finish(l))
}

/// Read a list of coordinates (a text element's x or y): §4.2's
/// list-of-Ts, "list-of-Ts ::= T | T comma-wsp list-of-Ts", the readings
/// taken by default.
pub fn parse_coordinates(value: &str) -> Result<Read<Vec<Length>>, SyntaxError> {
    parse_coordinates_with(value, false)
}

pub fn parse_coordinates_with(value: &str, strict_readings: bool) -> Result<Read<Vec<Length>>, SyntaxError> {
    let mut s = Scan::new(value, strict_readings);
    s.lead();
    let mut out = vec![attr_length(&mut s)?];
    s.trail();
    while !s.at_end() {
        if !s.comma_wsp() {
            return Err(s.err("a comma or white space"));
        }
        out.push(attr_length(&mut s)?);
        s.trail();
    }
    Ok(s.finish(out))
}

/// Whether a style sheet's length needs a unit when non-zero: CSS2's own
/// properties do, SVG's do not (SVG 1.1 §4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitRule {
    Css2Property,
    SvgProperty,
}

/// Read a style sheet's length or percentage (§4.2's style-sheet forms),
/// the whole of VALUE. A CSS2 property's unitless non-zero length is read
/// as px by default ([`Reading::UnitlessCss2Length`], decision 425); with
/// `strict_readings` it is the error CSS's rule ignores the declaration for.
pub fn parse_css_length(value: &str, rule: UnitRule) -> Result<Read<Length>, SyntaxError> {
    parse_css_length_with(value, rule, false)
}

pub fn parse_css_length_with(value: &str, rule: UnitRule, strict_readings: bool) -> Result<Read<Length>, SyntaxError> {
    let mut s = Scan::new(value, strict_readings);
    let value = s.css_number()?.ok_or_else(|| s.err("a number"))?;
    let mut unit = if s.eat(b'%') { Unit::Percent } else { unit(&mut s, true) };
    if unit == Unit::None && value != 0.0 && rule == UnitRule::Css2Property {
        if !(s.at_end() && s.read(Reading::UnitlessCss2Length, s.pos)) {
            return Err(s.err("a unit: a CSS2 property's non-zero length needs one"));
        }
        unit = Unit::Px;
    }
    s.end("a unit (em ex px in cm mm pt pc, any case; %) or the end")?;
    Ok(s.finish(Length { value, unit }))
}
