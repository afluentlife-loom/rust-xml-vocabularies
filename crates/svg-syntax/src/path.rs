//! Path data (SVG 1.1 §8.3): the generated grammar's events read into
//! typed segments.
//!
//! THE ERROR RULE is F.5's: "The general rule for error handling in path
//! data is that the SVG user agent shall render a ‘path’ element up to (but
//! not including) the path command containing the first error in the path
//! data specification." and "If a path data command contains an incorrect
//! set of parameters, then the given path data command is rendered up to and
//! including the last correctly defined path segment, even if that path
//! segment is a sub-component of a compound path data command, such as a
//! "lineto" with several pairs of coordinates." The generated parser stops
//! at the end of the last complete segment (§8.3.9: "consume as much of a
//! given BNF production as possible"), so [`PathData::segments`] is what
//! is rendered and [`PathData::error`] where the error is. §8.3.9: "the BNF
//! allows the path ‘d’ attribute to be empty. This is not an error, instead
//! it disables rendering of the path."
//!
//! A NON-FINITE NUMBER (decision 427). §8.3.9's number has no bound, so
//! "1e400" matches the grammar; read as an f64 it is an infinity, which no
//! renderer can draw. It is a path-data error at the segment holding it: the
//! segments before it are kept and [`PathData::error`] is the number's
//! offset — F.5's rule, "render a ‘path’ element up to (but not including)
//! the path command containing the first error", at the segment, as F.5's
//! second rule renders a command "up to and including the last correctly
//! defined path segment". Only overflow makes one: an underflow ("1e-400")
//! reads as 0. The grammar, and so the spine, is unchanged by it.
//!
//! IMPLICIT COMMANDS (§8.3.2, §8.3.4 and the others): a command's
//! arguments may repeat, each repetition a segment of the same command —
//! except moveto's: "If a moveto is followed by multiple pairs of
//! coordinates, the subsequent pairs are treated as implicit lineto
//! commands. Hence, implicit lineto commands will be relative if the moveto
//! is relative, and absolute if the moveto is absolute."

use crate::cst::{Event, Parser};
use crate::path_grammar::{svg_path, Rule};

/// One path segment, as written (relative or absolute).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    MoveTo { relative: bool, x: f64, y: f64 },
    /// `implicit': a coordinate pair after a moveto's first (§8.3.2).
    LineTo { relative: bool, x: f64, y: f64, implicit: bool },
    HorizontalLineTo { relative: bool, x: f64 },
    VerticalLineTo { relative: bool, y: f64 },
    CurveTo { relative: bool, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64 },
    SmoothCurveTo { relative: bool, x2: f64, y2: f64, x: f64, y: f64 },
    QuadraticCurveTo { relative: bool, x1: f64, y1: f64, x: f64, y: f64 },
    SmoothQuadraticCurveTo { relative: bool, x: f64, y: f64 },
    /// F.6.1's endpoint parameterization; the radii as written. A radius
    /// of 0 is read and a negative one is a path-data error at its command
    /// (SVG 1.1 §8.3.9: a radius is a nonnegative-number, no sign; decision 426,
    /// over F.5's "A non-positive radius value is an error."). What a 0 or
    /// an out-of-range radius DRAWS is the renderer's, not this reader's:
    /// F.6.2, and SVG 2 §9.5.1, "Arbitrary numerical values are permitted for
    /// all elliptical arc parameters (other than the boolean flags), but user
    /// agents must make the following adjustments for invalid values when
    /// rendering curves or calculating their geometry" — "If either rx or ry
    /// is 0, then this arc is treated as a straight line segment (a "lineto")
    /// joining the endpoints."
    Arc { relative: bool, rx: f64, ry: f64, x_axis_rotation: f64, large_arc: bool, sweep: bool, x: f64, y: f64 },
    ClosePath,
}

/// A `d' value read: the segments to render, and the byte offset of the
/// first error if the value did not all match (F.5).
#[derive(Clone, Debug, PartialEq)]
pub struct PathData {
    pub segments: Vec<Segment>,
    pub error: Option<usize>,
}

/// One command node of the parse: its letter and its arguments' text.
struct Command<'a> {
    letter: u8,
    args: Vec<&'a str>,
}

fn is_argument(rule: Rule) -> bool {
    matches!(rule, Rule::Coordinate | Rule::NonnegativeNumber | Rule::Number | Rule::Flag)
}

fn is_command(rule: Rule) -> bool {
    matches!(
        rule,
        Rule::Moveto
            | Rule::Closepath
            | Rule::Lineto
            | Rule::HorizontalLineto
            | Rule::VerticalLineto
            | Rule::Curveto
            | Rule::SmoothCurveto
            | Rule::QuadraticBezierCurveto
            | Rule::SmoothQuadraticBezierCurveto
            | Rule::EllipticalArc
    )
}

/// The events of a parse as commands: each command node's letter and the
/// text of its outermost argument nodes (a `number' inside a `coordinate'
/// is not another argument).
fn commands<'a>(input: &'a str, events: &[Event]) -> Vec<Command<'a>> {
    let mut stack: Vec<(Rule, usize)> = Vec::new();
    let mut args: Vec<&'a str> = Vec::new();
    let mut out = Vec::new();
    for ev in events {
        match *ev {
            Event::Open(rule, pos) => stack.push((rule, pos)),
            Event::Close(end) => {
                let (rule, start) = stack.pop().expect("a close has its open");
                if is_argument(rule) && !stack.iter().any(|(r, _)| is_argument(*r)) {
                    args.push(&input[start..end]);
                } else if is_command(rule) {
                    out.push(Command { letter: input.as_bytes()[start], args: std::mem::take(&mut args) });
                }
            }
        }
    }
    out
}

fn parse_events(input: &str) -> (usize, Vec<Event>) {
    let mut p = Parser::new(input);
    let matched = svg_path(&mut p);
    debug_assert!(matched, "svg-path matches every input: all of it is optional");
    (p.pos(), p.events().to_vec())
}

/// The parse as one comparable line, the CL generator's SPINE: each command
/// as its letter and its arguments' text, `M(100 -200) L(20 20) ', then
/// `|END'. The crate's tests compare it with the generator's own reading
/// (tests/data/path-oracle.tsv).
pub fn spine(input: &str) -> String {
    let (end, events) = parse_events(input);
    let mut s = String::new();
    for c in commands(input, &events) {
        s.push(c.letter as char);
        s.push('(');
        s.push_str(&c.args.join(" "));
        s.push_str(") ");
    }
    s.push_str(&format!("|{end}"));
    s
}

/// One segment's arguments as numbers, or the offset in INPUT of the first
/// that is not finite (decision 427).
fn numbers(input: &str, args: &[&str]) -> Result<Vec<f64>, usize> {
    args.iter()
        .map(|a| {
            let v: f64 = a.parse().expect("an argument the grammar matched");
            if v.is_finite() {
                Ok(v)
            } else {
                Err(a.as_ptr() as usize - input.as_ptr() as usize)
            }
        })
        .collect()
}

/// Read a `d' attribute value (§8.3).
pub fn parse_path(input: &str) -> PathData {
    let (end, events) = parse_events(input);
    let mut segments = Vec::new();
    for c in commands(input, &events) {
        let relative = c.letter.is_ascii_lowercase();
        let letter = c.letter.to_ascii_uppercase();
        let arity = match letter {
            b'Z' => {
                segments.push(Segment::ClosePath);
                continue;
            }
            b'H' | b'V' => 1,
            b'M' | b'L' | b'T' => 2,
            b'S' | b'Q' => 4,
            b'C' => 6,
            b'A' => 7,
            other => unreachable!("a command letter the grammar has not: {}", other as char),
        };
        for (i, args) in c.args.chunks(arity).enumerate() {
            let v = match numbers(input, args) {
                Ok(v) => v,
                Err(at) => return PathData { segments, error: Some(at) },
            };
            segments.push(match letter {
                b'M' if i == 0 => Segment::MoveTo { relative, x: v[0], y: v[1] },
                b'M' => Segment::LineTo { relative, x: v[0], y: v[1], implicit: true },
                b'L' => Segment::LineTo { relative, x: v[0], y: v[1], implicit: false },
                b'H' => Segment::HorizontalLineTo { relative, x: v[0] },
                b'V' => Segment::VerticalLineTo { relative, y: v[0] },
                b'C' => Segment::CurveTo { relative, x1: v[0], y1: v[1], x2: v[2], y2: v[3], x: v[4], y: v[5] },
                b'S' => Segment::SmoothCurveTo { relative, x2: v[0], y2: v[1], x: v[2], y: v[3] },
                b'Q' => Segment::QuadraticCurveTo { relative, x1: v[0], y1: v[1], x: v[2], y: v[3] },
                b'T' => Segment::SmoothQuadraticCurveTo { relative, x: v[0], y: v[1] },
                _ => Segment::Arc {
                    relative,
                    rx: v[0],
                    ry: v[1],
                    x_axis_rotation: v[2],
                    large_arc: v[3] == 1.0,
                    sweep: v[4] == 1.0,
                    x: v[5],
                    y: v[6],
                },
            });
        }
    }
    PathData { segments, error: (end < input.len()).then_some(end) }
}

impl PathData {
    /// Every segment's end point in absolute user coordinates, in order (a
    /// close path ends at its subpath's start). §8.3.2: "If a relative
    /// moveto (m) appears as the first element of the path, then it is
    /// treated as a pair of absolute coordinates. In this case, subsequent
    /// pairs of coordinates are treated as relative even though the initial
    /// moveto is interpreted as an absolute moveto." §8.3.3, of closepath:
    /// "At the end of the command, the new current point is set to the
    /// initial point of the current subpath."
    pub fn end_points(&self) -> Vec<(f64, f64)> {
        let (mut cx, mut cy, mut sx, mut sy) = (0.0, 0.0, 0.0, 0.0);
        let mut out = Vec::with_capacity(self.segments.len());
        for s in &self.segments {
            let rel = |r: bool, x: f64, y: f64| if r { (cx + x, cy + y) } else { (x, y) };
            let (x, y) = match *s {
                Segment::MoveTo { relative, x, y } => {
                    let p = rel(relative, x, y);
                    (sx, sy) = p;
                    p
                }
                Segment::LineTo { relative, x, y, .. }
                | Segment::CurveTo { relative, x, y, .. }
                | Segment::SmoothCurveTo { relative, x, y, .. }
                | Segment::QuadraticCurveTo { relative, x, y, .. }
                | Segment::SmoothQuadraticCurveTo { relative, x, y }
                | Segment::Arc { relative, x, y, .. } => rel(relative, x, y),
                Segment::HorizontalLineTo { relative, x } => (if relative { cx + x } else { x }, cy),
                Segment::VerticalLineTo { relative, y } => (cx, if relative { cy + y } else { y }),
                Segment::ClosePath => (sx, sy),
            };
            (cx, cy) = (x, y);
            out.push((x, y));
        }
        out
    }
}
