//! The `style' attribute (SVG 1.1 §6.12) as CSS declarations, for the
//! properties the scene uses, and the `class' attribute (§6.11).
//!
//! §6.12: "CSS inline style is specified by including semicolon-separated
//! property declarations of the form "name : value" within the ‘style’
//! attribute. Property declarations must follow CSS style rules thus CSS
//! defined properties (e.g. 'font-size') when having a <length> value must
//! include a unit (for non-zero values)." §6.7: declarations "in a ‘style’
//! attribute must only conform to CSS rules, which are generally more
//! lenient with regard to case sensitivity". So the values here are the
//! style-sheet forms of SVG 1.1 §4.2 (no exponent; units and keywords in any case).
//!
//! THE ERROR RULE is CSS's, which §6.12 defers to (CSS2 §4.2, "Rules for
//! handling parsing errors", not in the tracked copy): a declaration with an
//! unknown property or an illegal value is IGNORED and the rest kept. Each
//! ignored one is returned in [`Style::ignored`] with its offset and why, so
//! nothing is dropped silently.
//!
//! THE READINGS (decisions 424, 425; [`crate::Reading`]): by default a CSS2
//! property's unitless non-zero length (`font-size:22`, which the copy's own
//! cubic01 writes) is read as px and reported in [`Style::warnings`], as is
//! a decimal rgb() percentage; with `strict_readings` such a declaration is
//! ignored by CSS's rule and reported in [`Style::ignored`], as above.
//!
//! THE PROPERTIES: the scene's frames carry `class' and `visibility'
//! (docs/backlog/xforms-scene.xhtml §4.1) and its template `text-anchor'; the
//! substrate styles classes with fill, stroke, stroke-width, the opacities,
//! font-size and font-family, display and the colours (docs/backlog/xforms-scene.xhtml §3.2: "the class
//! attribute (styled by the substrate, never inline truth)").

use crate::color::{color, paint, Color, Paint};
use crate::length::{parse_css_length_with, Length, UnitRule};
use crate::lexical::{is_wsp, Scan};
use crate::{Read, SyntaxError, Warning};

#[derive(Clone, Debug, PartialEq)]
pub enum Property {
    Inherit,
    Paint(Paint),
    Color(Color),
    Length(Length),
    Number(f64),
    /// One of the property's keywords, lower case.
    Keyword(&'static str),
    /// font-family, as written (trimmed).
    FontFamily(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    /// The property name, lower case.
    pub name: &'static str,
    pub value: Property,
    pub important: bool,
}

/// A declaration CSS's rule ignores: its offset in the value, its text, and
/// why.
#[derive(Clone, Debug, PartialEq)]
pub struct Ignored {
    pub offset: usize,
    pub text: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub declarations: Vec<Declaration>,
    pub ignored: Vec<Ignored>,
    /// The readings taken in the declarations read, each at its offset in
    /// the style value.
    pub warnings: Vec<Warning>,
}

impl Style {
    /// The last declaration of NAME (CSS: a later declaration wins).
    pub fn get(&self, name: &str) -> Option<&Property> {
        self.declarations.iter().rev().find(|d| d.name == name).map(|d| &d.value)
    }
}

const VISIBILITY: &[&str] = &["visible", "hidden", "collapse"];
const TEXT_ANCHOR: &[&str] = &["start", "middle", "end"];
const DISPLAY: &[&str] = &[
    "inline", "block", "list-item", "run-in", "compact", "marker", "table", "inline-table",
    "table-row-group", "table-header-group", "table-footer-group", "table-row",
    "table-column-group", "table-column", "table-cell", "table-caption", "none",
];
const FONT_SIZE: &[&str] = &["xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "larger", "smaller"];

enum Kind {
    Paint,
    Color,
    /// a length or percentage; whether a non-zero one needs a unit
    Length(UnitRule),
    Number,
    Keywords(&'static [&'static str]),
    /// keywords, or a length (CSS2's rule) or percentage
    FontSize,
    FontFamily,
}

const PROPERTIES: &[(&str, Kind)] = &[
    ("fill", Kind::Paint),
    ("stroke", Kind::Paint),
    ("stroke-width", Kind::Length(UnitRule::SvgProperty)),
    ("opacity", Kind::Number),
    ("fill-opacity", Kind::Number),
    ("stroke-opacity", Kind::Number),
    ("visibility", Kind::Keywords(VISIBILITY)),
    ("display", Kind::Keywords(DISPLAY)),
    ("text-anchor", Kind::Keywords(TEXT_ANCHOR)),
    ("font-size", Kind::FontSize),
    ("font-family", Kind::FontFamily),
    ("color", Kind::Color),
    ("stop-color", Kind::Color),
];

fn keyword(value: &str, list: &'static [&'static str]) -> Option<&'static str> {
    list.iter().copied().find(|k| k.eq_ignore_ascii_case(value))
}

/// VALUE (trimmed, without !important) as property KIND's value, with the
/// readings taken (offsets in VALUE).
fn property_value(kind: &Kind, value: &str, strict_readings: bool) -> Result<Read<Property>, SyntaxError> {
    let plain = |p: Property| Read { value: p, warnings: Vec::new() };
    if value.eq_ignore_ascii_case("inherit") {
        return Ok(plain(Property::Inherit));
    }
    let length = |rule: UnitRule| {
        parse_css_length_with(value, rule, strict_readings).map(|r| Read { value: Property::Length(r.value), warnings: r.warnings })
    };
    match kind {
        Kind::Paint => {
            let mut s = Scan::new(value, strict_readings);
            let p = paint(&mut s, true)?;
            s.end("the end of the value")?;
            Ok(s.finish(Property::Paint(p)))
        }
        Kind::Color => {
            let mut s = Scan::new(value, strict_readings);
            let c = color(&mut s, true)?;
            s.end("the end of the value")?;
            Ok(s.finish(Property::Color(c)))
        }
        Kind::Length(rule) => length(*rule),
        Kind::Number => {
            let mut s = Scan::new(value, strict_readings);
            let n = s.css_number()?.ok_or_else(|| s.err("a number"))?;
            s.end("the end of the value")?;
            Ok(s.finish(Property::Number(n)))
        }
        Kind::Keywords(list) => keyword(value, list)
            .map(|k| plain(Property::Keyword(k)))
            .ok_or(SyntaxError { offset: 0, expected: "one of the property's keywords" }),
        Kind::FontSize => match keyword(value, FONT_SIZE) {
            Some(k) => Ok(plain(Property::Keyword(k))),
            None => length(UnitRule::Css2Property),
        },
        Kind::FontFamily => Ok(plain(Property::FontFamily(value.to_string()))),
    }
}

/// VALUE with each CSS comment blanked to spaces (offsets kept).
fn without_comments(value: &str) -> String {
    let mut out = value.as_bytes().to_vec();
    let mut i = 0;
    while let Some(open) = value[i..].find("/*").map(|k| k + i) {
        let close = value[open + 2..].find("*/").map(|k| k + open + 4).unwrap_or(value.len());
        out[open..close].iter_mut().for_each(|b| *b = b' ');
        i = close;
    }
    String::from_utf8(out).expect("blanking ASCII keeps UTF-8")
}

/// The byte ranges of VALUE's declarations: split at each `;' outside
/// quotes and parentheses.
fn declaration_ranges(value: &str) -> Vec<(usize, usize)> {
    let (mut out, mut start, mut depth, mut quote) = (Vec::new(), 0, 0i32, None::<u8>);
    for (i, b) in value.bytes().enumerate() {
        match (quote, b) {
            (Some(q), _) if b == q => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'(') => depth += 1,
            (None, b')') => depth -= 1,
            (None, b';') if depth <= 0 => {
                out.push((start, i));
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push((start, value.len()));
    out
}

fn is_ident(name: &str) -> bool {
    let body = name.strip_prefix('-').unwrap_or(name);
    let mut chars = body.chars();
    chars.next().map_or(false, |c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// One declaration's text (trimmed, not empty) read, with its readings
/// (offsets in DECL), or why CSS's rule ignores it.
fn declaration(decl: &str, strict_readings: bool) -> Result<(Declaration, Vec<Warning>), String> {
    let colon = decl.find(':').ok_or("no `:' between a name and a value")?;
    let name = decl[..colon].trim();
    if !is_ident(name) {
        return Err(format!("`{name}' is not a property name"));
    }
    let mut val = decl[colon + 1..].trim();
    let val_at = decl.len() - decl[colon + 1..].trim_start().len();
    let mut important = false;
    if let Some(bang) = val.rfind('!') {
        if val[bang + 1..].trim().eq_ignore_ascii_case("important") {
            important = true;
            val = val[..bang].trim_end();
        }
    }
    if val.is_empty() {
        return Err("an empty value".into());
    }
    let lower = name.to_ascii_lowercase();
    let (pname, kind) = PROPERTIES
        .iter()
        .find(|(p, _)| *p == lower)
        .ok_or_else(|| format!("`{lower}' is not a property this reader knows"))?;
    property_value(kind, val, strict_readings)
        .map(|r| {
            let warnings = r.warnings.into_iter().map(|w| Warning { offset: w.offset + val_at, ..w }).collect();
            (Declaration { name: pname, value: r.value, important }, warnings)
        })
        .map_err(|e| format!("{pname}: {e}"))
}

/// Read a `style' attribute value, or a style sheet's declaration block
/// (the text between its braces): §6.12's "name : value" declarations, the
/// readings taken by default.
pub fn parse_style(value: &str) -> Style {
    parse_style_with(value, false)
}

pub fn parse_style_with(value: &str, strict_readings: bool) -> Style {
    let text = without_comments(value);
    let mut style = Style::default();
    for (start, end) in declaration_ranges(&text) {
        let raw = &text[start..end];
        let lead = raw.len() - raw.trim_start().len();
        let decl = raw.trim();
        if decl.is_empty() {
            continue;
        }
        match declaration(decl, strict_readings) {
            Ok((d, warnings)) => {
                style.declarations.push(d);
                style.warnings.extend(warnings.into_iter().map(|w| Warning { offset: w.offset + start + lead, ..w }));
            }
            Err(reason) => style.ignored.push(Ignored { offset: start + lead, text: decl.to_string(), reason }),
        }
    }
    style
}

/// Read a `class' attribute value: §6.11, "Multiple class names must be
/// separated by white space characters."
pub fn parse_class(value: &str) -> Vec<&str> {
    value.split(|c: char| c.is_ascii() && is_wsp(c as u8)).filter(|s| !s.is_empty()).collect()
}
