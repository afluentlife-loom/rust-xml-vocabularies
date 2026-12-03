//! Transform lists (SVG 1.1 §7.6), by hand from §7.6's BNF:
//!
//! ```text
//! transform-list:
//!     wsp* transforms? wsp*
//! transforms:
//!     transform
//!     | transform comma-wsp+ transforms
//! transform:
//!     matrix | translate | scale | rotate | skewX | skewY
//! matrix:
//!     "matrix" wsp* "(" wsp*
//!        number comma-wsp
//!        number comma-wsp
//!        number comma-wsp
//!        number comma-wsp
//!        number comma-wsp
//!        number wsp* ")"
//! translate:
//!     "translate" wsp* "(" wsp* number ( comma-wsp number )? wsp* ")"
//! scale:
//!     "scale" wsp* "(" wsp* number ( comma-wsp number )? wsp* ")"
//! rotate:
//!     "rotate" wsp* "(" wsp* number ( comma-wsp number comma-wsp number )? wsp* ")"
//! skewX:
//!     "skewX" wsp* "(" wsp* number wsp* ")"
//! skewY:
//!     "skewY" wsp* "(" wsp* number wsp* ")"
//! ```
//!
//! with §8.3.9's number, comma-wsp and wsp. So, by the copy: a comma-wsp is
//! REQUIRED between a matrix's numbers and between translate's, scale's
//! and rotate's (`translate(10-20)' is an error, where path data reads
//! `10-20' as two numbers), and at least one between two transforms
//! (`translate(1)scale(2)' is an error). The whole value is the error's
//! element's (F.2); there is no partial list.
//!
//! THE READINGS (decision 424; [`crate::Reading`]): by default both
//! separators may be missing. Between a transform's numbers that is SVG 2's
//! grammar — §8.5 defines the attribute "as defined in [css-transforms-1]",
//! whose §7.2 writes ""translate" wsp* "(" wsp* number ( comma-wsp? number
//! )? wsp* ")"" and the like for scale, rotate and matrix; between two
//! transforms it is only the browsers', since that CSS Transforms 1 §7.2 keeps "transform |
//! transform comma-wsp transforms". Each is reported; with `strict_readings`
//! each is refused, as above.
//!
//! A number that is not finite ("1e400") is the list's error at the number,
//! in both modes (decision 442).

use crate::lexical::Scan;
use crate::{Read, Reading, SyntaxError};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Transform {
    /// matrix(a b c d e f): "equivalent to applying the transformation
    /// matrix [a b c d e f]".
    Matrix([f64; 6]),
    /// "If <ty> is not provided, it is assumed to be zero."
    Translate { tx: f64, ty: Option<f64> },
    /// "If <sy> is not provided, it is assumed to be equal to <sx>."
    Scale { sx: f64, sy: Option<f64> },
    /// "rotate(<rotate-angle> [<cx> <cy>])", degrees.
    Rotate { angle: f64, center: Option<(f64, f64)> },
    SkewX(f64),
    SkewY(f64),
}

impl Transform {
    /// The transform as [a b c d e f], §7.4's matrix form: translate is [1 0
    /// 0 1 tx ty], scale [sx 0 0 sy 0 0], rotate [cos(a) sin(a) -sin(a)
    /// cos(a) 0 0] (about a centre: translate(cx, cy) rotate(a)
    /// translate(-cx, -cy)), skewX [1 0 tan(a) 1 0 0], skewY [1 tan(a) 0 1 0
    /// 0].
    pub fn to_matrix(&self) -> [f64; 6] {
        match *self {
            Transform::Matrix(m) => m,
            Transform::Translate { tx, ty } => [1.0, 0.0, 0.0, 1.0, tx, ty.unwrap_or(0.0)],
            Transform::Scale { sx, sy } => [sx, 0.0, 0.0, sy.unwrap_or(sx), 0.0, 0.0],
            Transform::Rotate { angle, center } => {
                let (s, c) = angle.to_radians().sin_cos();
                let r = [c, s, -s, c, 0.0, 0.0];
                match center {
                    None => r,
                    Some((cx, cy)) => multiply(&multiply(&[1.0, 0.0, 0.0, 1.0, cx, cy], &r), &[1.0, 0.0, 0.0, 1.0, -cx, -cy]),
                }
            }
            Transform::SkewX(a) => [1.0, 0.0, a.to_radians().tan(), 1.0, 0.0, 0.0],
            Transform::SkewY(a) => [1.0, a.to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
        }
    }
}

/// M · N for SVG's [a b c d e f] matrices.
pub fn multiply(m: &[f64; 6], n: &[f64; 6]) -> [f64; 6] {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

/// The list's net matrix: "the net effect is as if each transform had been
/// specified separately in the order provided" (§7.6), so left to right.
pub fn net_matrix(list: &[Transform]) -> [f64; 6] {
    list.iter().fold([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |acc, t| multiply(&acc, &t.to_matrix()))
}

fn number(s: &mut Scan) -> Result<f64, SyntaxError> {
    s.bnf_number()?.ok_or_else(|| s.err("a number"))
}

/// A comma-wsp between two numbers, or by default none where a number
/// begins ([`Reading::NoSeparatorBetweenNumbers`]).
fn separates(s: &mut Scan) -> bool {
    s.comma_wsp() || (s.at_number() && s.read(Reading::NoSeparatorBetweenNumbers, s.pos))
}

fn sep(s: &mut Scan) -> Result<(), SyntaxError> {
    if separates(s) {
        Ok(())
    } else {
        Err(s.err("a comma or white space"))
    }
}

/// ( comma-wsp number )… K times, all or nothing. A reading taken in a
/// group given back is not given back with it, and need not be: what the
/// group began with — a separator and a number, or a number's first
/// character — stands where the `)' must, so the transform is an error and
/// its readings go with it (cl plan-0244 S3: removing a give-back of the
/// readings here turned no test red). A non-finite number in the group is
/// not a group given back: it is the transform's error (decision 442).
fn optional_numbers(s: &mut Scan, k: usize) -> Result<Option<Vec<f64>>, SyntaxError> {
    let start = s.pos;
    let mut out = Vec::with_capacity(k);
    for _ in 0..k {
        match if separates(s) { s.bnf_number()? } else { None } {
            Some(n) => out.push(n),
            None => {
                s.pos = start;
                return Ok(None);
            }
        }
    }
    Ok(Some(out))
}

fn close(s: &mut Scan) -> Result<(), SyntaxError> {
    s.skip_wsp();
    if s.eat(b')') {
        Ok(())
    } else {
        Err(s.err("`)'"))
    }
}

const NAMES: [&str; 6] = ["matrix", "translate", "scale", "rotate", "skewX", "skewY"];

fn transform(s: &mut Scan) -> Result<Transform, SyntaxError> {
    let name = NAMES.iter().find(|n| s.eat_lit(n)).ok_or_else(|| s.err("a transform name"))?;
    s.skip_wsp();
    if !s.eat(b'(') {
        return Err(s.err("`('"));
    }
    s.skip_wsp();
    let first = number(s)?;
    let t = match *name {
        "matrix" => {
            let mut m = [first, 0.0, 0.0, 0.0, 0.0, 0.0];
            for v in m.iter_mut().skip(1) {
                sep(s)?;
                *v = number(s)?;
            }
            Transform::Matrix(m)
        }
        "translate" => Transform::Translate { tx: first, ty: optional_numbers(s, 1)?.map(|v| v[0]) },
        "scale" => Transform::Scale { sx: first, sy: optional_numbers(s, 1)?.map(|v| v[0]) },
        "rotate" => Transform::Rotate { angle: first, center: optional_numbers(s, 2)?.map(|v| (v[0], v[1])) },
        "skewX" => Transform::SkewX(first),
        _ => Transform::SkewY(first),
    };
    close(s)?;
    Ok(t)
}

/// Read a `transform' attribute value (§7.6's transform-list), the readings
/// taken by default.
pub fn parse_transform_list(value: &str) -> Result<Read<Vec<Transform>>, SyntaxError> {
    parse_transform_list_with(value, false)
}

pub fn parse_transform_list_with(value: &str, strict_readings: bool) -> Result<Read<Vec<Transform>>, SyntaxError> {
    let mut s = Scan::new(value, strict_readings);
    let mut out = Vec::new();
    s.skip_wsp();
    if !s.at_end() {
        out.push(transform(&mut s)?);
        loop {
            // comma-wsp+ transform, or the end's wsp*
            let before = s.pos;
            let mut seps = 0;
            while s.comma_wsp() {
                seps += 1;
            }
            if s.at_end() {
                // wsp* at the end is the list's own; a comma there is not
                if s.slice(before, s.pos).bytes().any(|b| b == b',') {
                    return Err(crate::SyntaxError { offset: before + s.slice(before, s.pos).find(',').unwrap(), expected: "a transform after the comma" });
                }
                break;
            }
            if seps == 0
                && !(NAMES.iter().any(|n| s.rest().starts_with(n.as_bytes()))
                    && s.read(Reading::NoSeparatorBetweenTransforms, s.pos))
            {
                return Err(s.err("a comma or white space between transforms"));
            }
            out.push(transform(&mut s)?);
        }
    }
    s.end("the end of the transform list")?;
    Ok(s.finish(out))
}
