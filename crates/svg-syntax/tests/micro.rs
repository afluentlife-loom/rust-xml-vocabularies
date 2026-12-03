//! The hand-written parsers' cells (cl plan-0239 H2): the copy's prose
//! examples and the edges of its grammars, each expectation from the copy.
//! Since cl plan-0244 (decisions 424, 425) each parser reads by default what
//! browsers read beyond the copy, reported, and refuses it under
//! `strict_readings`: a value the copy reads is pinned through [`both`]
//! (the same value in both modes, no warning by default); a value the copy
//! refuses is pinned strict, and where a reading reads it, by default too.

use weft_svg_syntax::color::IccColor;
use weft_svg_syntax::length::{parse_css_length, parse_css_length_with, UnitRule};
use weft_svg_syntax::style::Property;
use weft_svg_syntax::transform::net_matrix;
use weft_svg_syntax::{
    parse_class, parse_color, parse_color_with, parse_coordinates, parse_coordinates_with, parse_length,
    parse_length_with, parse_number, parse_number_with, parse_paint, parse_paint_with, parse_style, parse_style_with,
    parse_transform_list, parse_transform_list_with, Color, Length, Paint, Read, Reading, SyntaxError, Transform, Unit,
    Warning,
};

fn len(value: f64, unit: Unit) -> Length {
    Length { value, unit }
}

/// A value the copy reads: read alike by default and under strict_readings,
/// with no reading taken by default — then the value, or the error both give.
fn both<T: PartialEq + std::fmt::Debug>(
    value: &str,
    parse: fn(&str, bool) -> Result<Read<T>, SyntaxError>,
) -> Result<T, SyntaxError> {
    let (default, strict) = (parse(value, false), parse(value, true));
    match (&default, &strict) {
        (Ok(d), Ok(s)) => {
            assert_eq!(d.value, s.value, "{value:?}: the modes read it differently");
            assert!(d.warnings.is_empty(), "{value:?}: a reading taken where the copy reads: {:?}", d.warnings);
        }
        (Err(d), Err(s)) => assert_eq!(d, s, "{value:?}: the modes refuse it differently"),
        _ => panic!("{value:?}: default {default:?}, strict {strict:?}"),
    }
    strict.map(|r| r.value)
}

fn w(offset: usize, reading: Reading) -> Warning {
    Warning { offset, reading }
}

// ---------------------------------------------------------------- §7.6

#[test]
fn transform_lists() {
    // §7.6's example: four transforms, applied in order
    let tl = |v: &str| both(v, parse_transform_list_with);
    let t = tl("translate(-10,-20) scale(2) rotate(45) translate(5,10)").unwrap();
    assert_eq!(
        t,
        vec![
            Transform::Translate { tx: -10.0, ty: Some(-20.0) },
            Transform::Scale { sx: 2.0, sy: None },
            Transform::Rotate { angle: 45.0, center: None },
            Transform::Translate { tx: 5.0, ty: Some(10.0) },
        ]
    );
    assert_eq!(tl("rotate(45, 10, 10)").unwrap(), vec![Transform::Rotate { angle: 45.0, center: Some((10.0, 10.0)) }]);
    assert_eq!(tl("translate(10)").unwrap()[0].to_matrix(), [1.0, 0.0, 0.0, 1.0, 10.0, 0.0]);
    assert_eq!(tl("scale(2)").unwrap()[0].to_matrix(), [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]);
    assert_eq!(tl("matrix(1 0 0 1 0 0)").unwrap(), vec![Transform::Matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])]);
    // no comma-wsp between transforms: refused by the copy (and by CSS
    // Transforms 1 §7.2), read by default (decision 424)
    assert_eq!(parse_transform_list_with("skewX(30)skewY(-1e1)", true).map(|_| ()).unwrap_err().offset, 9);
    assert_eq!(
        parse_transform_list("skewX(30)skewY(-1e1)"),
        Ok(Read { value: vec![Transform::SkewX(30.0), Transform::SkewY(-10.0)], warnings: vec![w(9, Reading::NoSeparatorBetweenTransforms)] })
    );
    assert_eq!(tl("  skewX(30) , ,skewY(-1e1)  ").unwrap(), vec![Transform::SkewX(30.0), Transform::SkewY(-10.0)]);
    assert_eq!(tl("").unwrap(), vec![]);
    assert_eq!(tl(" \t").unwrap(), vec![]);
    // the scene's node position: translate(X Y), white space as the comma-wsp
    assert_eq!(tl("translate(40 120)").unwrap(), vec![Transform::Translate { tx: 40.0, ty: Some(120.0) }]);
    // the number is §8.3.9's: "5." and "1.e1" are numbers here
    assert_eq!(tl("scale(5. 1.e1)").unwrap(), vec![Transform::Scale { sx: 5.0, sy: Some(10.0) }]);
}

#[test]
fn transform_lists_the_copy_refuses() {
    for (value, offset) in [
        ("translate(1)scale(2)", 12),   // no comma-wsp between transforms
        ("matrix(1,0,0,1,0)", 16),      // five numbers
        ("translate(10-20)", 12),       // comma-wsp required between numbers
        ("rotate(45, 10)", 9),          // a centre is two numbers: the list stops after 45
        ("translate(1),", 12),          // a comma with no transform after it
        ("Translate(1)", 0),            // names are case-sensitive
        ("translate (1", 12),           // unclosed
        ("scale()", 6),                 // a number is required
    ] {
        assert_eq!(parse_transform_list_with(value, true).map(|_| ()).map_err(|e| e.offset), Err(offset), "{value:?}");
    }
    // refused in both modes: no reading reads these
    for value in ["matrix(1,0,0,1,0)", "rotate(45, 10)", "translate(1),", "Translate(1)", "translate (1", "scale()"] {
        assert!(both(value, parse_transform_list_with).is_err(), "{value:?}");
    }
}

/// Decision 424: the two separators §7.6 requires, read by default and
/// reported (between numbers, CSS Transforms 1 §7.2's `comma-wsp?').
#[test]
fn transform_lists_read_by_default() {
    assert_eq!(
        parse_transform_list("translate(1)scale(2)"),
        Ok(Read {
            value: vec![Transform::Translate { tx: 1.0, ty: None }, Transform::Scale { sx: 2.0, sy: None }],
            warnings: vec![w(12, Reading::NoSeparatorBetweenTransforms)],
        })
    );
    assert_eq!(
        parse_transform_list("translate(10-20)"),
        Ok(Read { value: vec![Transform::Translate { tx: 10.0, ty: Some(-20.0) }], warnings: vec![w(12, Reading::NoSeparatorBetweenNumbers)] })
    );
    let m = parse_transform_list("matrix(1-2-3-4-5-6)").unwrap();
    assert_eq!(m.value, vec![Transform::Matrix([1.0, -2.0, -3.0, -4.0, -5.0, -6.0])]);
    assert_eq!(m.warnings, [8, 10, 12, 14, 16].map(|o| w(o, Reading::NoSeparatorBetweenNumbers)).to_vec());
    // a group given back after a reading: the transform is an error
    assert_eq!(parse_transform_list("rotate(45-10)").map_err(|e| e.offset), Err(9));
    assert_eq!(
        parse_transform_list("rotate(45-10-10)").map(|r| r.value),
        Ok(vec![Transform::Rotate { angle: 45.0, center: Some((-10.0, -10.0)) }])
    );
    // no transform name after the missing separator: the strict error
    assert_eq!(parse_transform_list("translate(1)x"), parse_transform_list_with("translate(1)x", true));
}

#[test]
fn net_matrix_is_left_to_right() {
    // translate(cx, cy) rotate(a) translate(-cx, -cy) is rotate(a, cx, cy)
    let about = both("rotate(90, 10, 0)", parse_transform_list_with).unwrap();
    let spelled = both("translate(10,0) rotate(90) translate(-10,0)", parse_transform_list_with).unwrap();
    let (a, b) = (net_matrix(&about), net_matrix(&spelled));
    assert!(a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 1e-12), "{a:?} {b:?}");
}

// ---------------------------------------------------------------- §4.2

#[test]
fn lengths_in_attributes() {
    let parse_length = |v: &str| both(v, parse_length_with);
    let parse_number = |v: &str| both(v, parse_number_with);
    let parse_coordinates = |v: &str| both(v, parse_coordinates_with);
    assert_eq!(parse_length("10"), Ok(len(10.0, Unit::None)));
    assert_eq!(parse_length("10px"), Ok(len(10.0, Unit::Px)));
    assert_eq!(parse_length("2.5em"), Ok(len(2.5, Unit::Em)));
    assert_eq!(parse_length("50%"), Ok(len(50.0, Unit::Percent)));
    assert_eq!(parse_length("1e2mm"), Ok(len(100.0, Unit::Mm)));
    assert_eq!(parse_length("-3.5pt"), Ok(len(-3.5, Unit::Pt)));
    assert_eq!(parse_length(".5in"), Ok(len(0.5, Unit::In)));
    assert_eq!(parse_length("+4ex"), Ok(len(4.0, Unit::Ex)));
    assert_eq!(parse_length("3pc"), Ok(len(3.0, Unit::Pc)));
    assert_eq!(parse_length("12cm"), Ok(len(12.0, Unit::Cm)));
    assert_eq!(parse_length("1.5E-1"), Ok(len(0.15, Unit::None)));
    for (value, offset) in [
        ("10PX", 2),   // "The unit identifier, if present, must be in lower case"
        ("5.", 1),     // an attribute number needs a digit after the point
        ("1.e3", 1),
        ("10 px", 2),  // no white space before the unit
        (" 10", 0),    // nor around the value
        ("%", 0),
        ("", 0),
        ("10q", 2),
    ] {
        assert_eq!(parse_length_with(value, true).map_err(|e| e.offset), Err(offset), "{value:?}");
    }
    // refused in both modes
    for value in ["10 px", "%", "", "10q"] {
        assert!(parse_length(value).is_err(), "{value:?}");
    }
    assert_eq!(parse_number("-1.5e+3"), Ok(-1500.0));
    assert_eq!(parse_number("1e"), Err(weft_svg_syntax::SyntaxError { offset: 1, expected: "the end of the number" }));
    assert_eq!(parse_coordinates("10 20,30 , 40%"), Ok(vec![len(10.0, Unit::None), len(20.0, Unit::None), len(30.0, Unit::None), len(40.0, Unit::Percent)]));
}

#[test]
fn lengths_in_style_sheets() {
    let css2 = |v: &str| both(v, |v, strict| parse_css_length_with(v, UnitRule::Css2Property, strict));
    let svg = |v: &str| both(v, |v, strict| parse_css_length_with(v, UnitRule::SvgProperty, strict));
    assert_eq!(css2("10PX"), Ok(len(10.0, Unit::Px)));
    assert_eq!(css2("120%"), Ok(len(120.0, Unit::Percent)));
    assert_eq!(css2("0"), Ok(len(0.0, Unit::None)));
    assert_eq!(svg("3"), Ok(len(3.0, Unit::None)));
    // "For properties defined in CSS2 [CSS2], a length unit identifier must be provided (for non-zero values)"
    assert!(parse_css_length_with("22", UnitRule::Css2Property, true).is_err());
    // ... read as px by default (decision 425), reported where the unit is missing
    assert_eq!(
        parse_css_length("22", UnitRule::Css2Property),
        Ok(Read { value: len(22.0, Unit::Px), warnings: vec![w(2, Reading::UnitlessCss2Length)] })
    );
    // no exponent in a style sheet
    assert_eq!(svg("1e2px").map_err(|e| e.offset), Err(1));
    assert_eq!(css2("22x").map_err(|e| e.offset), Err(2));
}

// ---------------------------------------------------------------- §4.2, §4.4, F.4

#[test]
fn colours() {
    let parse_color = |v: &str| both(v, parse_color_with);
    // "#fb0 expands to #ffbb00"
    assert_eq!(parse_color("#fb0"), Ok(Color::Hex { rgb: [0xff, 0xbb, 0x00], short: true }));
    // "rgb(255,255,255) = rgb(100%,100%,100%) = #FFF"
    let white = [255, 255, 255];
    assert_eq!(parse_color("rgb(255,255,255)").unwrap().to_rgb8(), white);
    assert_eq!(parse_color("rgb(100%,100%,100%)").unwrap().to_rgb8(), white);
    assert_eq!(parse_color("#FFF").unwrap().to_rgb8(), white);
    assert_eq!(parse_color("#00ff7F"), Ok(Color::Hex { rgb: [0, 255, 127], short: false }));
    // "the case-insensitive string "rgb("", wsp around the numbers
    assert_eq!(parse_color("RGB(0,0,0)"), Ok(Color::Rgb([0, 0, 0])));
    assert_eq!(parse_color("rGb( 1 , 2 , 3 )"), Ok(Color::Rgb([1, 2, 3])));
    // keywords case-insensitively
    assert_eq!(parse_color("CornflowerBlue"), Ok(Color::Keyword { name: "cornflowerblue", rgb: [100, 149, 237] }));
    // F.4: out of range is not an error; clamped on request
    assert_eq!(parse_color("rgb(300,-5,0)"), Ok(Color::Rgb([300, -5, 0])));
    assert_eq!(parse_color("rgb(300,-5,0)").unwrap().to_rgb8(), [255, 0, 0]);
    assert_eq!(parse_color("rgb(50%,0%,150%)").unwrap().to_rgb8(), [128, 0, 255]);
    for (value, offset) in [
        ("#ffff", 1),              // three or six digits
        ("#ff", 1),
        ("rgb(1,2)", 7),
        ("rgb(50.5%,0%,0%)", 6),   // the grammar's percentages are integers
        ("rgb(1%,2,3%)", 8),       // all integers or all percentages
        ("notacolour", 0),
        ("red ", 3),
        ("currentColor", 0),       // paint, not a colour
    ] {
        assert_eq!(parse_color_with(value, true).map_err(|e| e.offset), Err(offset), "{value:?}");
    }
    for value in ["#ffff", "#ff", "rgb(1,2)", "rgb(1%,2,3%)", "notacolour", "currentColor", "rgb(1.5,2,3)"] {
        assert!(parse_color(value).is_err(), "{value:?}");
    }
    // by default a decimal percentage (SVG 2 through CSS Color 3) and white
    // space around the value are read, each reported (decision 424)
    let c = weft_svg_syntax::parse_color("rgb(50.5%,0%,0%)").unwrap();
    assert_eq!(c.value, Color::RgbPercent([50.5, 0.0, 0.0]));
    assert_eq!(c.value.to_rgb8(), [129, 0, 0]);
    assert_eq!(c.warnings, vec![w(4, Reading::NonIntegerPercentage)]);
    assert_eq!(weft_svg_syntax::parse_color("red ").map(|c| c.warnings), Ok(vec![w(3, Reading::WhiteSpaceAroundValue)]));
}

/// Decision 428: the CSS2 system colour keywords SVG 1.1 §4.2 admits stay refused, in
/// both modes — the scene has no user environment to take them from.
#[test]
fn system_colours_refused_in_both_modes() {
    for value in ["ButtonFace", "buttonface", "WindowText", "Highlight"] {
        assert_eq!(both(value, parse_color_with).map_err(|e| e.offset), Err(0), "{value:?}");
    }
}

// ---------------------------------------------------------------- §11.2

#[test]
fn paint() {
    let parse_paint = |v: &str| both(v, parse_paint_with);
    assert_eq!(parse_paint("none"), Ok(Paint::None));
    assert_eq!(parse_paint("currentColor"), Ok(Paint::CurrentColor));
    assert_eq!(parse_paint("inherit"), Ok(Paint::Inherit));
    assert_eq!(parse_paint("#888888"), Ok(Paint::Color(Color::Hex { rgb: [0x88, 0x88, 0x88], short: false }, None)));
    assert_eq!(parse_paint("url(#MyGradient)"), Ok(Paint::Server { iri: "#MyGradient".into(), fallback: None }));
    assert_eq!(
        parse_paint("url(#g) red"),
        Ok(Paint::Server { iri: "#g".into(), fallback: Some(Box::new(Paint::Color(Color::Keyword { name: "red", rgb: [255, 0, 0] }, None))) })
    );
    assert_eq!(
        parse_paint("#CD853F icc-color(acmecmyk, 0.11, 0.48, 0.83, 0.00)"),
        Ok(Paint::Color(
            Color::Hex { rgb: [0xcd, 0x85, 0x3f], short: false },
            Some(IccColor { name: "acmecmyk".into(), values: vec![0.11, 0.48, 0.83, 0.0] })
        ))
    );
    // in an attribute a keyword is case-sensitive (§6.7): strictly refused;
    // by default read and reported (decision 443, paint_keyword_case)
    assert_eq!(parse_paint_with("None", true).map_err(|e| e.offset), Err(0));
    assert_eq!(weft_svg_syntax::parse_paint("None").map(|p| p.warnings), Ok(vec![w(0, Reading::PaintKeywordCase)]));
    assert!(parse_paint("url(#g)red").is_err());
}

/// Decision 443: a paint keyword in an attribute in any case, read by
/// default and reported at the keyword (SVG 2 §4.2's case resolution),
/// refused under strict_readings at the base's offset. A style sheet reads
/// any case with no reading (§6.7), and a colour keyword is matched "case
/// insensitively" by SVG 1.1 itself: no reading either.
#[test]
fn paint_keyword_case() {
    let r = |o: usize| vec![w(o, Reading::PaintKeywordCase)];
    for (value, paint) in [
        ("None", Paint::None),
        ("NONE", Paint::None),
        ("CurrentColor", Paint::CurrentColor),
        ("currentcolor", Paint::CurrentColor),
        ("INHERIT", Paint::Inherit),
    ] {
        assert_eq!(parse_paint(value), Ok(Read { value: paint, warnings: r(0) }), "{value:?}");
        assert_eq!(parse_paint_with(value, true).map_err(|e| e.offset), Err(0), "{value:?}");
    }
    assert_eq!(
        parse_paint("url(#g) None"),
        Ok(Read { value: Paint::Server { iri: "#g".into(), fallback: Some(Box::new(Paint::None)) }, warnings: r(8) })
    );
    assert_eq!(parse_paint_with("url(#g) None", true).map_err(|e| e.offset), Err(8));
    assert_eq!(
        parse_paint(" None"),
        Ok(Read { value: Paint::None, warnings: vec![w(0, Reading::WhiteSpaceAroundValue), w(1, Reading::PaintKeywordCase)] })
    );
    // the copy's own spellings and the colour keywords: no reading
    for (value, paint) in [
        ("none", Paint::None),
        ("currentColor", Paint::CurrentColor),
        ("inherit", Paint::Inherit),
        ("RED", Paint::Color(Color::Keyword { name: "red", rgb: [255, 0, 0] }, None)),
        ("CornflowerBlue", Paint::Color(Color::Keyword { name: "cornflowerblue", rgb: [100, 149, 237] }, None)),
    ] {
        assert_eq!(both(value, parse_paint_with), Ok(paint), "{value:?}");
    }
    // refused in both modes: by default the keyword is read and the rest is not
    assert_eq!(parse_paint("Nonesuch").map_err(|e| e.offset), Err(4));
    assert_eq!(parse_paint_with("Nonesuch", true).map_err(|e| e.offset), Err(0));
    let s = parse_style("fill:NONE;stroke:CurrentColor");
    assert_eq!((s.get("fill"), s.get("stroke")), (Some(&Property::Paint(Paint::None)), Some(&Property::Paint(Paint::CurrentColor))));
    assert!(s.warnings.is_empty() && s.ignored.is_empty());
}

/// Decision 464: `url(' in an attribute in any case, read exactly as
/// `url(' by default and reported at the notation (the reading decision 443
/// gave `inherit'), refused under strict_readings at the base's offset; the
/// IRI is kept as written. A style sheet reads it in any case with no
/// reading (§6.7), as at the base.
#[test]
fn paint_url_case() {
    let server = |iri: &str, fallback: Option<Paint>| Paint::Server { iri: iri.into(), fallback: fallback.map(Box::new) };
    let red = Paint::Color(Color::Keyword { name: "red", rgb: [255, 0, 0] }, None);
    let r = |o: usize| w(o, Reading::PaintKeywordCase);
    for (value, paint, warnings) in [
        ("URL(#g)", server("#g", None), vec![r(0)]),
        ("Url(#g)", server("#g", None), vec![r(0)]),
        ("uRl(#g) red", server("#g", Some(red.clone())), vec![r(0)]),
        ("URL(#g) None", server("#g", Some(Paint::None)), vec![r(0), r(8)]),
        ("URL(#G)", server("#G", None), vec![r(0)]),
        (" URL(#g)", server("#g", None), vec![w(0, Reading::WhiteSpaceAroundValue), r(1)]),
    ] {
        assert_eq!(parse_paint(value), Ok(Read { value: paint, warnings }), "{value:?}");
        assert_eq!(parse_paint_with(value, true).map_err(|e| e.offset), Err(0), "{value:?}");
    }
    // past the notation, the base's own errors
    assert_eq!(parse_paint("URL(#g").map_err(|e| e.offset), Err(4));
    assert_eq!(parse_paint_with("URL(#g", true).map_err(|e| e.offset), Err(0));
    // the copy's own spelling: no reading; not the notation: refused in both
    assert_eq!(both("url(#g)", parse_paint_with), Ok(server("#g", None)));
    assert_eq!(both("url(#g) red", parse_paint_with), Ok(server("#g", Some(red))));
    for value in ["URL (#g)", "URLx(#g)"] {
        assert_eq!(both(value, parse_paint_with).map_err(|e| e.offset), Err(0), "{value:?}");
    }
    for strict in [false, true] {
        let s = parse_style_with("fill:URL(#a);stroke:Url(#b) none", strict);
        assert_eq!(
            (s.get("fill"), s.get("stroke")),
            (Some(&Property::Paint(server("#a", None))), Some(&Property::Paint(server("#b", Some(Paint::None)))))
        );
        assert!(s.warnings.is_empty() && s.ignored.is_empty());
    }
}

/// Decision 442: a number that is not finite is an error at the number,
/// everywhere outside path data (which has decision 427's rule), the same
/// in both modes; an underflow reads as 0.
#[test]
fn non_finite_numbers_refused_in_both_modes() {
    let at = |e: SyntaxError| {
        assert_eq!(e.expected, "a finite number");
        e.offset
    };
    for (value, offset) in [("1e400", 0), ("-1e400px", 0), ("1E400%", 0)] {
        assert_eq!(both(value, parse_length_with).map_err(at), Err(offset), "{value:?}");
    }
    assert_eq!(both("1e400", parse_number_with).map_err(at), Err(0));
    assert_eq!(both("0 1e400", parse_coordinates_with).map_err(at), Err(2));
    for (value, offset) in [
        ("translate(1e400)", 10),
        ("translate(0 1e400)", 12),
        ("matrix(1 0 0 1 0 -1e400)", 17),
        ("rotate(45 1e400 0)", 10),
        ("skewX(1e400)", 6),
        ("scale(1) skewY(-1e400)", 15),
    ] {
        assert_eq!(both(value, parse_transform_list_with).map_err(at), Err(offset), "{value:?}");
    }
    assert_eq!(both("#fff icc-color(p, 1e400)", parse_paint_with).map_err(at), Err(18));
    // the largest and the smallest read; an underflow is 0
    assert_eq!(both("1e308", parse_length_with), Ok(len(1e308, Unit::None)));
    assert_eq!(both("1e-400", parse_length_with), Ok(len(0.0, Unit::None)));
    assert_eq!(both("translate(1e308 -1e-400)", parse_transform_list_with), Ok(vec![Transform::Translate { tx: 1e308, ty: Some(-0.0) }]));
    // a style sheet has no exponent: a 310-digit number overflows there
    let big = format!("1{}", "0".repeat(309));
    for rule in [UnitRule::Css2Property, UnitRule::SvgProperty] {
        assert_eq!(parse_css_length_with(&format!("{big}px"), rule, false).map_err(at), Err(0));
        assert_eq!(parse_css_length_with(&format!("{big}px"), rule, true).map_err(at), Err(0));
    }
    for strict in [false, true] {
        let s = parse_style_with(&format!("fill:red;stroke-width:{big};opacity:{big};stroke:blue"), strict);
        assert_eq!(s.declarations.iter().map(|d| d.name).collect::<Vec<_>>(), ["fill", "stroke"]);
        assert_eq!(
            s.ignored.iter().map(|i| (i.offset, i.reason.as_str())).collect::<Vec<_>>(),
            [(9, "stroke-width: expected a finite number at offset 0"), (333, "opacity: expected a finite number at offset 0")]
        );
    }
    // an rgb() decimal percentage (a reading) that overflows: at the number by
    // default; strictly the decimal percentage is refused first, at its `.'
    let rgb = format!("rgb({big}.5%,0%,0%)");
    assert_eq!(weft_svg_syntax::parse_color(&rgb).map_err(at), Err(4));
    assert_eq!(parse_color_with(&rgb, true).map_err(|e| e.offset), Err(314));
}

// ---------------------------------------------------------------- §6.11, §6.12

#[test]
fn style_attribute() {
    // §6.4 / §6.12's example
    let s = parse_style("fill: red; stroke: blue; stroke-width: 3");
    assert!(s.ignored.is_empty(), "{:?}", s.ignored);
    assert_eq!(s.get("fill"), Some(&Property::Paint(Paint::Color(Color::Keyword { name: "red", rgb: [255, 0, 0] }, None))));
    assert_eq!(s.get("stroke-width"), Some(&Property::Length(len(3.0, Unit::None))));
    // the scene's own properties
    let s = parse_style("visibility:hidden;TEXT-ANCHOR: Middle ; opacity:.5;display:none");
    assert!(s.ignored.is_empty(), "{:?}", s.ignored);
    assert_eq!(s.get("visibility"), Some(&Property::Keyword("hidden")));
    assert_eq!(s.get("text-anchor"), Some(&Property::Keyword("middle")));
    assert_eq!(s.get("opacity"), Some(&Property::Number(0.5)));
    // CSS's rule: a bad declaration is ignored, the rest kept, the later wins
    let text = "fill:red; stroke-width:1e2; bogus:1; fill:blue !important;; font-size:22; font-size:12pt; x";
    let s = parse_style_with(text, true);
    assert_eq!(s.get("fill"), Some(&Property::Paint(Paint::Color(Color::Keyword { name: "blue", rgb: [0, 0, 255] }, None))));
    assert!(s.declarations.iter().any(|d| d.name == "fill" && d.important));
    assert_eq!(s.get("font-size"), Some(&Property::Length(len(12.0, Unit::Pt))));
    let ignored: Vec<&str> = s.ignored.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(ignored, vec!["stroke-width:1e2", "bogus:1", "font-size:22", "x"]);
    assert_eq!(s.ignored[0].offset, 10);
    assert!(s.warnings.is_empty());
    // by default `font-size:22' is read as 22px and reported where its unit
    // is missing (decision 425); the rest as strictly
    let s = parse_style(text);
    let ignored: Vec<&str> = s.ignored.iter().map(|i| i.text.as_str()).collect();
    assert_eq!(ignored, vec!["stroke-width:1e2", "bogus:1", "x"]);
    assert!(s.declarations.iter().any(|d| d.name == "font-size" && d.value == Property::Length(len(22.0, Unit::Px))));
    assert_eq!(s.get("font-size"), Some(&Property::Length(len(12.0, Unit::Pt))));
    assert_eq!(s.warnings, vec![w(text.find("font-size:22").unwrap() + 12, Reading::UnitlessCss2Length)]);
    let s = parse_style(" font-size : 22 ;fill:rgb(10.5%,0%,0%)");
    assert_eq!(s.get("font-size"), Some(&Property::Length(len(22.0, Unit::Px))));
    assert_eq!(s.warnings, vec![w(15, Reading::UnitlessCss2Length), w(26, Reading::NonIntegerPercentage)]);
    // comments, quotes and url() keep their semicolons
    let s = parse_style("/* a; b */ fill: url(#a;b) none; font-family: \"A;B\", serif");
    assert!(s.ignored.is_empty(), "{:?}", s.ignored);
    assert_eq!(s.get("font-family"), Some(&Property::FontFamily("\"A;B\", serif".into())));
    assert_eq!(s.get("fill"), Some(&Property::Paint(Paint::Server { iri: "#a;b".into(), fallback: Some(Box::new(Paint::None)) })));
    assert_eq!(parse_style("stroke: inherit").get("stroke"), Some(&Property::Inherit));
    assert!(parse_style("").declarations.is_empty());
}

#[test]
fn class_attribute() {
    // the scene's class: validity, then readonly, then required (xforms-scene §4.1)
    assert_eq!(parse_class("invalid readonly required"), vec!["invalid", "readonly", "required"]);
    assert_eq!(parse_class("  edge\tselected\n"), vec!["edge", "selected"]);
    assert_eq!(parse_class("current"), vec!["current"]);
    assert!(parse_class(" ").is_empty());
}

/// Decision 424: each of the copy's refusals a browser reads, read by
/// default with its reading reported at its offset.
#[test]
fn readings_taken_by_default() {
    let r = |o: usize, k: Reading| vec![w(o, k)];
    assert_eq!(parse_length(" 10"), Ok(Read { value: len(10.0, Unit::None), warnings: r(0, Reading::WhiteSpaceAroundValue) }));
    assert_eq!(parse_length("10 "), Ok(Read { value: len(10.0, Unit::None), warnings: r(2, Reading::WhiteSpaceAroundValue) }));
    assert_eq!(parse_length("5."), Ok(Read { value: len(5.0, Unit::None), warnings: r(1, Reading::TrailingDecimalPoint) }));
    assert_eq!(parse_length("1.e3"), Ok(Read { value: len(1000.0, Unit::None), warnings: r(1, Reading::TrailingDecimalPoint) }));
    assert_eq!(parse_length("5.em"), Ok(Read { value: len(5.0, Unit::Em), warnings: r(1, Reading::TrailingDecimalPoint) }));
    assert_eq!(parse_length("10PX"), Ok(Read { value: len(10.0, Unit::Px), warnings: r(2, Reading::UpperCaseUnit) }));
    assert_eq!(parse_length("2Em"), Ok(Read { value: len(2.0, Unit::Em), warnings: r(1, Reading::UpperCaseUnit) }));
    assert_eq!(parse_number("5."), Ok(Read { value: 5.0, warnings: r(1, Reading::TrailingDecimalPoint) }));
    assert_eq!(parse_number("1.e3"), Ok(Read { value: 1000.0, warnings: r(1, Reading::TrailingDecimalPoint) }));
    // two forms in one value: both, in offset order
    assert_eq!(
        parse_length(" 5. "),
        Ok(Read {
            value: len(5.0, Unit::None),
            warnings: vec![w(0, Reading::WhiteSpaceAroundValue), w(2, Reading::TrailingDecimalPoint), w(3, Reading::WhiteSpaceAroundValue)],
        })
    );
    assert_eq!(
        parse_coordinates(" 10 20PX,5. "),
        Ok(Read {
            value: vec![len(10.0, Unit::None), len(20.0, Unit::Px), len(5.0, Unit::None)],
            warnings: vec![w(0, Reading::WhiteSpaceAroundValue), w(6, Reading::UpperCaseUnit), w(10, Reading::TrailingDecimalPoint), w(11, Reading::WhiteSpaceAroundValue)],
        })
    );
    let red = Paint::Color(Color::Keyword { name: "red", rgb: [255, 0, 0] }, None);
    assert_eq!(parse_paint(" red"), Ok(Read { value: red.clone(), warnings: r(0, Reading::WhiteSpaceAroundValue) }));
    assert_eq!(parse_paint("red\n"), Ok(Read { value: red, warnings: r(3, Reading::WhiteSpaceAroundValue) }));
    assert_eq!(parse_color(" #fff").map(|c| c.warnings), Ok(r(0, Reading::WhiteSpaceAroundValue)));
    // white space INSIDE a value is no reading: still refused
    assert_eq!(parse_length("10 px").map_err(|e| e.offset), Err(2));
    assert_eq!(parse_length("  ").map_err(|e| e.offset), Err(2));
}

/// The same cells under strict_readings: each refused as SVG 1.1 refuses it,
/// at the offset the crate gave before the readings existed (cl plan-0244
/// s1-known-bad.txt).
#[test]
fn readings_refused_when_strict() {
    let at = |r: Result<(), SyntaxError>| r.map_err(|e| e.offset);
    for (value, offset) in [(" 10", 0), ("10 ", 2), ("5.", 1), ("1.e3", 1), ("10PX", 2), (" 5. ", 0), ("5.em", 1)] {
        assert_eq!(at(parse_length_with(value, true).map(|_| ())), Err(offset), "{value:?}");
    }
    for (value, offset) in [("5.", 1), ("1.e3", 1)] {
        assert_eq!(at(parse_number_with(value, true).map(|_| ())), Err(offset), "{value:?}");
    }
    for (value, offset) in [(" red", 0), ("red ", 3)] {
        assert_eq!(at(parse_paint_with(value, true).map(|_| ())), Err(offset), "{value:?}");
    }
    for (value, offset) in [("translate(1)scale(2)", 12), ("translate(10-20)", 12), ("matrix(1-2-3-4-5-6)", 8), ("rotate(45-10-10)", 9)] {
        assert_eq!(at(parse_transform_list_with(value, true).map(|_| ())), Err(offset), "{value:?}");
    }
    for (value, offset) in [("rgb(50.5%,0%,0%)", 6), (" #fff", 0)] {
        assert_eq!(at(parse_color_with(value, true).map(|_| ())), Err(offset), "{value:?}");
    }
    assert_eq!(at(parse_css_length_with("22", UnitRule::Css2Property, true).map(|_| ())), Err(2));
    let s = parse_style_with("font-size:22", true);
    assert_eq!((s.declarations.len(), s.ignored.len(), s.warnings.len()), (0, 1, 0));
}
