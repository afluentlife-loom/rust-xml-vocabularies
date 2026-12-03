//! Colours (SVG 1.1 §4.2, §4.4) and paint (§11.2).
//!
//! SVG 1.1 §4.2: "color ::= "#" hexdigit hexdigit hexdigit (hexdigit hexdigit
//! hexdigit)? | "rgb(" wsp* integer comma integer comma integer wsp* ")" |
//! "rgb(" wsp* integer "%" comma integer "%" comma integer "%" wsp* ")" |
//! color-keyword", "hexdigit ::= [0-9A-Fa-f]", "comma ::= wsp* "," wsp*",
//! where "color-keyword matches (case insensitively) one of the color
//! keywords listed in Recognized color keyword names"; "An RGB
//! start-function is the case-insensitive string "rgb(""; "The three-digit
//! RGB notation (#rgb) is converted into six-digit form (#rrggbb) by
//! replicating digits, not by adding zeros. For example, #fb0 expands to
//! #ffbb00"; "The integer value 255 corresponds to 100%". The CSS2 system
//! colour keywords the copy also admits (CSS2 §18.2) are not read here, in
//! either mode (decision 428): the scene has no user environment to take
//! them from.
//!
//! THE READINGS (decision 424; [`crate::Reading`]): by default an rgb()
//! percentage may be a decimal number, which is SVG 2's: "For any <color>
//! value, all color syntaxes defined in CSS Color Module Level 3 must be
//! supported", whose percentages are CSS numbers; and a colour or paint
//! attribute may have white space around it; and a paint keyword (`none',
//! `currentColor', `inherit') in an attribute may be in any case (decision
//! 443, SVG 2 §4.2's case resolution; [`crate::Reading::PaintKeywordCase`]),
//! and so may `url(' (decision 464: `URL(#g)' reads as `url(#g)', the IRI
//! as written; a style sheet reads it in any case already).
//! Each is reported; with `strict_readings` each is refused, as above.
//!
//! An ICC colour value, or an rgb() decimal percentage, that is not finite
//! is an error at the number in both modes (decision 442); rgb()'s integers
//! are kept as written and clamped (F.4).
//!
//! F.4: "Color values are not in error if they are out-of-range ... it is
//! acceptable for user agents to clamp color values as early as parse
//! time." The components are kept as written; [`Color::to_rgb8`] clamps.

use crate::lexical::Scan;
use crate::{Read, Reading, SyntaxError};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Color {
    /// #rgb (`short') or #rrggbb, expanded.
    Hex { rgb: [u8; 3], short: bool },
    /// rgb(r, g, b), the integers as written.
    Rgb([i64; 3]),
    /// rgb(r%, g%, b%), the percentages as written: integers, or by default
    /// decimals ([`Reading::NonIntegerPercentage`]).
    RgbPercent([f64; 3]),
    /// A §4.4 keyword (lower case) and its table value.
    Keyword { name: &'static str, rgb: [u8; 3] },
}

impl Color {
    /// sRGB bytes, out-of-range components clamped (F.4); a percentage is
    /// p × 255 / 100, rounded.
    pub fn to_rgb8(&self) -> [u8; 3] {
        let clamp = |v: i64| v.clamp(0, 255) as u8;
        match *self {
            Color::Hex { rgb, .. } | Color::Keyword { rgb, .. } => rgb,
            Color::Rgb(c) => c.map(clamp),
            Color::RgbPercent(c) => c.map(|p| clamp((p.clamp(0.0, 100.0) * 255.0 / 100.0).round() as i64)),
        }
    }
}

/// §4.4, "Recognized color keyword names": the 147 rows of the copy's table,
/// in its order.
pub const KEYWORDS: [(&str, [u8; 3]); 147] = [
    ("aliceblue", [240, 248, 255]),
    ("antiquewhite", [250, 235, 215]),
    ("aqua", [0, 255, 255]),
    ("aquamarine", [127, 255, 212]),
    ("azure", [240, 255, 255]),
    ("beige", [245, 245, 220]),
    ("bisque", [255, 228, 196]),
    ("black", [0, 0, 0]),
    ("blanchedalmond", [255, 235, 205]),
    ("blue", [0, 0, 255]),
    ("blueviolet", [138, 43, 226]),
    ("brown", [165, 42, 42]),
    ("burlywood", [222, 184, 135]),
    ("cadetblue", [95, 158, 160]),
    ("chartreuse", [127, 255, 0]),
    ("chocolate", [210, 105, 30]),
    ("coral", [255, 127, 80]),
    ("cornflowerblue", [100, 149, 237]),
    ("cornsilk", [255, 248, 220]),
    ("crimson", [220, 20, 60]),
    ("cyan", [0, 255, 255]),
    ("darkblue", [0, 0, 139]),
    ("darkcyan", [0, 139, 139]),
    ("darkgoldenrod", [184, 134, 11]),
    ("darkgray", [169, 169, 169]),
    ("darkgreen", [0, 100, 0]),
    ("darkgrey", [169, 169, 169]),
    ("darkkhaki", [189, 183, 107]),
    ("darkmagenta", [139, 0, 139]),
    ("darkolivegreen", [85, 107, 47]),
    ("darkorange", [255, 140, 0]),
    ("darkorchid", [153, 50, 204]),
    ("darkred", [139, 0, 0]),
    ("darksalmon", [233, 150, 122]),
    ("darkseagreen", [143, 188, 143]),
    ("darkslateblue", [72, 61, 139]),
    ("darkslategray", [47, 79, 79]),
    ("darkslategrey", [47, 79, 79]),
    ("darkturquoise", [0, 206, 209]),
    ("darkviolet", [148, 0, 211]),
    ("deeppink", [255, 20, 147]),
    ("deepskyblue", [0, 191, 255]),
    ("dimgray", [105, 105, 105]),
    ("dimgrey", [105, 105, 105]),
    ("dodgerblue", [30, 144, 255]),
    ("firebrick", [178, 34, 34]),
    ("floralwhite", [255, 250, 240]),
    ("forestgreen", [34, 139, 34]),
    ("fuchsia", [255, 0, 255]),
    ("gainsboro", [220, 220, 220]),
    ("ghostwhite", [248, 248, 255]),
    ("gold", [255, 215, 0]),
    ("goldenrod", [218, 165, 32]),
    ("gray", [128, 128, 128]),
    ("grey", [128, 128, 128]),
    ("green", [0, 128, 0]),
    ("greenyellow", [173, 255, 47]),
    ("honeydew", [240, 255, 240]),
    ("hotpink", [255, 105, 180]),
    ("indianred", [205, 92, 92]),
    ("indigo", [75, 0, 130]),
    ("ivory", [255, 255, 240]),
    ("khaki", [240, 230, 140]),
    ("lavender", [230, 230, 250]),
    ("lavenderblush", [255, 240, 245]),
    ("lawngreen", [124, 252, 0]),
    ("lemonchiffon", [255, 250, 205]),
    ("lightblue", [173, 216, 230]),
    ("lightcoral", [240, 128, 128]),
    ("lightcyan", [224, 255, 255]),
    ("lightgoldenrodyellow", [250, 250, 210]),
    ("lightgray", [211, 211, 211]),
    ("lightgreen", [144, 238, 144]),
    ("lightgrey", [211, 211, 211]),
    ("lightpink", [255, 182, 193]),
    ("lightsalmon", [255, 160, 122]),
    ("lightseagreen", [32, 178, 170]),
    ("lightskyblue", [135, 206, 250]),
    ("lightslategray", [119, 136, 153]),
    ("lightslategrey", [119, 136, 153]),
    ("lightsteelblue", [176, 196, 222]),
    ("lightyellow", [255, 255, 224]),
    ("lime", [0, 255, 0]),
    ("limegreen", [50, 205, 50]),
    ("linen", [250, 240, 230]),
    ("magenta", [255, 0, 255]),
    ("maroon", [128, 0, 0]),
    ("mediumaquamarine", [102, 205, 170]),
    ("mediumblue", [0, 0, 205]),
    ("mediumorchid", [186, 85, 211]),
    ("mediumpurple", [147, 112, 219]),
    ("mediumseagreen", [60, 179, 113]),
    ("mediumslateblue", [123, 104, 238]),
    ("mediumspringgreen", [0, 250, 154]),
    ("mediumturquoise", [72, 209, 204]),
    ("mediumvioletred", [199, 21, 133]),
    ("midnightblue", [25, 25, 112]),
    ("mintcream", [245, 255, 250]),
    ("mistyrose", [255, 228, 225]),
    ("moccasin", [255, 228, 181]),
    ("navajowhite", [255, 222, 173]),
    ("navy", [0, 0, 128]),
    ("oldlace", [253, 245, 230]),
    ("olive", [128, 128, 0]),
    ("olivedrab", [107, 142, 35]),
    ("orange", [255, 165, 0]),
    ("orangered", [255, 69, 0]),
    ("orchid", [218, 112, 214]),
    ("palegoldenrod", [238, 232, 170]),
    ("palegreen", [152, 251, 152]),
    ("paleturquoise", [175, 238, 238]),
    ("palevioletred", [219, 112, 147]),
    ("papayawhip", [255, 239, 213]),
    ("peachpuff", [255, 218, 185]),
    ("peru", [205, 133, 63]),
    ("pink", [255, 192, 203]),
    ("plum", [221, 160, 221]),
    ("powderblue", [176, 224, 230]),
    ("purple", [128, 0, 128]),
    ("red", [255, 0, 0]),
    ("rosybrown", [188, 143, 143]),
    ("royalblue", [65, 105, 225]),
    ("saddlebrown", [139, 69, 19]),
    ("salmon", [250, 128, 114]),
    ("sandybrown", [244, 164, 96]),
    ("seagreen", [46, 139, 87]),
    ("seashell", [255, 245, 238]),
    ("sienna", [160, 82, 45]),
    ("silver", [192, 192, 192]),
    ("skyblue", [135, 206, 235]),
    ("slateblue", [106, 90, 205]),
    ("slategray", [112, 128, 144]),
    ("slategrey", [112, 128, 144]),
    ("snow", [255, 250, 250]),
    ("springgreen", [0, 255, 127]),
    ("steelblue", [70, 130, 180]),
    ("tan", [210, 180, 140]),
    ("teal", [0, 128, 128]),
    ("thistle", [216, 191, 216]),
    ("tomato", [255, 99, 71]),
    ("turquoise", [64, 224, 208]),
    ("violet", [238, 130, 238]),
    ("wheat", [245, 222, 179]),
    ("white", [255, 255, 255]),
    ("whitesmoke", [245, 245, 245]),
    ("yellow", [255, 255, 0]),
    ("yellowgreen", [154, 205, 50]),
];

fn hex(b: u8) -> Option<u8> {
    (b as char).to_digit(16).map(|d| d as u8)
}

/// A colour at S (no surrounding white space).
pub(crate) fn color(s: &mut Scan, css: bool) -> Result<Color, SyntaxError> {
    let start = s.pos;
    if s.eat(b'#') {
        let digits: Vec<u8> = s.rest().iter().map_while(|&b| hex(b)).collect();
        return match digits.len() {
            3 => {
                s.pos += 3;
                Ok(Color::Hex { rgb: [digits[0] * 17, digits[1] * 17, digits[2] * 17], short: true })
            }
            6 => {
                s.pos += 6;
                Ok(Color::Hex { rgb: [digits[0] * 16 + digits[1], digits[2] * 16 + digits[3], digits[4] * 16 + digits[5]], short: false })
            }
            _ => Err(s.err("three or six hexadecimal digits")),
        };
    }
    if s.eat_ci("rgb(") {
        s.skip_wsp();
        let mut c = [0i64; 3];
        let mut pc = [0f64; 3];
        let mut percent = None;
        for i in 0..3 {
            if i > 0 {
                s.skip_wsp();
                if !s.eat(b',') {
                    return Err(s.err("`,'"));
                }
                s.skip_wsp();
            }
            let at = s.pos;
            c[i] = s.integer().ok_or_else(|| s.err("an integer"))?;
            pc[i] = c[i] as f64;
            if s.peek() == Some(b'.') && !s.strict() {
                // a decimal percentage: CSS's number, then `%'
                let after_int = s.pos;
                s.pos = at;
                match s.css_number()? {
                    Some(n) if s.peek() == Some(b'%') && s.read(Reading::NonIntegerPercentage, at) => pc[i] = n,
                    _ => s.pos = after_int,
                }
            }
            let p = s.eat(b'%');
            match percent {
                None => percent = Some(p),
                Some(q) if q != p => return Err(s.err("all three components integers, or all three percentages")),
                _ => {}
            }
        }
        s.skip_wsp();
        if !s.eat(b')') {
            return Err(s.err("`)'"));
        }
        return Ok(if percent == Some(true) { Color::RgbPercent(pc) } else { Color::Rgb(c) });
    }
    let word_end = s.rest().iter().position(|b| !b.is_ascii_alphabetic()).unwrap_or(s.rest().len());
    let word = s.slice(start, start + word_end);
    let _ = css; // keywords are case-insensitive in both forms (§4.2)
    match KEYWORDS.iter().find(|(name, _)| name.eq_ignore_ascii_case(word)) {
        Some(&(name, rgb)) if !word.is_empty() => {
            s.pos += word_end;
            Ok(Color::Keyword { name, rgb })
        }
        _ => Err(s.err("a colour: #rgb, #rrggbb, rgb(…) or a colour keyword")),
    }
}

/// Read a colour attribute value (color, stop-color, …; §4.2), the readings
/// taken by default.
pub fn parse_color(value: &str) -> Result<Read<Color>, SyntaxError> {
    parse_color_with(value, false)
}

pub fn parse_color_with(value: &str, strict_readings: bool) -> Result<Read<Color>, SyntaxError> {
    let mut s = Scan::new(value, strict_readings);
    s.lead();
    let c = color(&mut s, false)?;
    s.trail();
    s.end("the end of the colour")?;
    Ok(s.finish(c))
}

/// An ICC colour after an sRGB one (§4.2): "icccolor ::= "icc-color(" name
/// (comma-wsp number)+ ")"", "name ::= [^,()#x20#x9#xD#xA]".
#[derive(Clone, Debug, PartialEq)]
pub struct IccColor {
    pub name: String,
    pub values: Vec<f64>,
}

/// §11.2: "<paint>: none | currentColor | <color> [<icccolor>] | <funciri>
/// [ none | currentColor | <color> [<icccolor>] ] | inherit".
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    None,
    CurrentColor,
    Color(Color, Option<IccColor>),
    /// "If the IRI reference is not valid ... then the paint method
    /// following the <funciri> ... is used if provided; otherwise, the
    /// document is in error".
    Server { iri: String, fallback: Option<Box<Paint>> },
    Inherit,
}

fn icc_color(s: &mut Scan) -> Result<Option<IccColor>, SyntaxError> {
    if !s.eat_lit("icc-color(") {
        return Ok(None);
    }
    let start = s.pos;
    while s.peek().map_or(false, |b| !matches!(b, b',' | b'(' | b')') && !crate::lexical::is_wsp(b)) {
        s.pos += 1;
    }
    if s.pos == start {
        return Err(s.err("a colour profile name"));
    }
    let name = s.slice(start, s.pos).to_string();
    let mut values = Vec::new();
    while s.comma_wsp() {
        values.push(s.attr_number()?.ok_or_else(|| s.err("a number"))?);
    }
    if values.is_empty() {
        return Err(s.err("a comma or white space, then a number"));
    }
    if !s.eat(b')') {
        return Err(s.err("`)'"));
    }
    Ok(Some(IccColor { name, values }))
}

/// Paint keyword K at S (or `url(', the paint server's functional
/// notation): in a style sheet in any case (§6.7); in an attribute exactly,
/// or by default in any case ([`Reading::PaintKeywordCase`]).
fn keyword(s: &mut Scan, k: &str, css: bool) -> bool {
    if css {
        return s.eat_ci(k);
    }
    let at = s.pos;
    if s.eat_lit(k) {
        return true;
    }
    if s.eat_ci(k) {
        if s.read(Reading::PaintKeywordCase, at) {
            return true;
        }
        s.pos = at;
    }
    false
}

/// none | currentColor | <color> [<icccolor>], at S.
fn simple_paint(s: &mut Scan, css: bool) -> Result<Paint, SyntaxError> {
    let keyword = |s: &mut Scan, k: &str| keyword(s, k, css);
    if keyword(s, "none") {
        return Ok(Paint::None);
    }
    if keyword(s, "currentColor") {
        return Ok(Paint::CurrentColor);
    }
    let c = color(s, css)?;
    let before = s.pos;
    s.skip_wsp();
    match icc_color(s)? {
        Some(icc) => Ok(Paint::Color(c, Some(icc))),
        None => {
            s.pos = before;
            Ok(Paint::Color(c, None))
        }
    }
}

/// A paint at S; CSS: keywords any case (§6.7).
pub(crate) fn paint(s: &mut Scan, css: bool) -> Result<Paint, SyntaxError> {
    if keyword(s, "inherit", css) {
        return Ok(Paint::Inherit);
    }
    if keyword(s, "url(", css) {
        let start = s.pos;
        let len = s.rest().iter().position(|&b| b == b')').ok_or_else(|| s.err("`)'"))?;
        let iri = s.slice(start, start + len).trim().to_string();
        s.pos += len + 1;
        let before = s.pos;
        s.skip_wsp();
        if s.at_end() {
            s.pos = before;
            return Ok(Paint::Server { iri, fallback: None });
        }
        if s.pos == before {
            return Err(s.err("white space before the fallback paint"));
        }
        let fallback = simple_paint(s, css)?;
        return Ok(Paint::Server { iri, fallback: Some(Box::new(fallback)) });
    }
    simple_paint(s, css)
}

/// Read a fill or stroke attribute value (§11.2), the readings taken by
/// default.
pub fn parse_paint(value: &str) -> Result<Read<Paint>, SyntaxError> {
    parse_paint_with(value, false)
}

pub fn parse_paint_with(value: &str, strict_readings: bool) -> Result<Read<Paint>, SyntaxError> {
    let mut s = Scan::new(value, strict_readings);
    s.lead();
    let p = paint(&mut s, false)?;
    s.trail();
    s.end("the end of the paint")?;
    Ok(s.finish(p))
}
