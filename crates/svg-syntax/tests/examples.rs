//! Every micro-syntax value in the copy's examples (chapters 4, 6, 7, 8, 11,
//! appendix F), as the CL generator lifted them into spec-examples.tsv, read
//! by its parser — and §4.4's keyword table against the crate's.

mod common;

use common::{rows, SPEC_EXAMPLES};
use weft_svg_syntax::color::KEYWORDS;
use weft_svg_syntax::{
    parse_class, parse_color, parse_color_with, parse_coordinates_with, parse_length_with, parse_paint_with,
    parse_path, parse_style_with, parse_transform_list_with, Color, Read, Reading, Warning,
};

/// The examples that break the copy's own rules: (example, attribute or
/// selector, value). cubic01's style sheet sets `font-size:22', and §6.12
/// says "CSS defined properties (e.g. 'font-size') when having a <length>
/// value must include a unit (for non-zero values)" (§4.2 likewise); under
/// strict_readings CSS's rule then ignores the declaration, and the reader
/// reports it. By default (decision 425) it is read as 22px, and these are
/// the only examples that take a reading: (example, selector, value, the
/// readings taken).
const BREAKS_ITS_OWN_RULE: &[(&str, &str, &str)] = &[("cubic01", ".Label", " font-size:22; font-family:Verdana ")];
const READ_BY_DEFAULT: &[(&str, &str, &str, &[Reading])] =
    &[("cubic01", ".Label", " font-size:22; font-family:Verdana ", &[Reading::UnitlessCss2Length])];

/// VALUE read as KIND: its typed value (Debug), and the readings taken.
fn read(kind: &str, value: &str, strict: bool) -> Result<(String, Vec<Warning>), String> {
    fn typed<T: std::fmt::Debug>(r: Result<Read<T>, weft_svg_syntax::SyntaxError>) -> Result<(String, Vec<Warning>), String> {
        r.map(|r| (format!("{:?}", r.value), r.warnings)).map_err(|e| e.to_string())
    }
    match kind {
        "path" => {
            let p = parse_path(value);
            match p.error {
                None => Ok((format!("{:?}", p.segments), vec![])),
                Some(at) => Err(format!("path data error at {at}")),
            }
        }
        "transform" => typed(parse_transform_list_with(value, strict)),
        "length" => typed(parse_length_with(value, strict)),
        "coordinates" => typed(parse_coordinates_with(value, strict)),
        "paint" => typed(parse_paint_with(value, strict)),
        "color" => typed(parse_color_with(value, strict)),
        "class" => {
            if parse_class(value).is_empty() {
                Err("no class name".into())
            } else {
                Ok((format!("{:?}", parse_class(value)), vec![]))
            }
        }
        "style" | "declarations" => {
            let s = parse_style_with(value, strict);
            if s.ignored.is_empty() {
                Ok((format!("{:?}", s.declarations), s.warnings))
            } else {
                Err(s.ignored.iter().map(|i| format!("{:?} ignored: {}", i.text, i.reason)).collect::<Vec<_>>().join("; "))
            }
        }
        other => panic!("a kind this test does not know: {other}"),
    }
}

#[test]
fn every_example_value() {
    let all = rows(SPEC_EXAMPLES);
    let cells: Vec<&Vec<String>> = all.iter().filter(|r| r[0] != "color-keyword").collect();
    assert!(cells.len() >= 500, "{} cells", cells.len());
    let mut wrong = Vec::new();
    let (mut broke, mut warned) = (0, 0);
    for r in &cells {
        let (kind, chapter, example, attr, value) = (&r[0], &r[1], &r[2], &r[3], &r[4]);
        let expected_break = BREAKS_ITS_OWN_RULE.iter().find(|(ex, a, v)| ex == example && a == attr && v == value);
        let strict = read(kind, value, true);
        match (&strict, expected_break) {
            (Ok(_), None) => {}
            (Err(_), Some(_)) => broke += 1,
            (Ok(_), Some(_)) => wrong.push(format!("{chapter}:{example} {attr}={value:?}: read strictly, but listed as breaking a rule")),
            (Err(why), None) => wrong.push(format!("{chapter}:{example} {kind} {attr}={value:?}: {why}")),
        }
        // by default: every value read; the strict reading's value with no
        // warning, or one READ_BY_DEFAULT lists with exactly its readings
        let expected_reading = READ_BY_DEFAULT.iter().find(|(ex, a, v, _)| ex == example && a == attr && v == value);
        match (read(kind, value, false), &strict, expected_reading) {
            (Ok((_, w)), _, Some((.., readings))) if w.iter().map(|w| w.reading).eq(readings.iter().copied()) => warned += 1,
            (Ok((v, w)), Ok((sv, _)), None) if w.is_empty() && &v == sv => {}
            (got, _, _) => wrong.push(format!("{chapter}:{example} {kind} {attr}={value:?}: by default {got:?}, strictly {strict:?}")),
        }
    }
    assert_eq!(broke, BREAKS_ITS_OWN_RULE.len(), "every listed break seen");
    assert_eq!(warned, READ_BY_DEFAULT.len(), "every listed reading seen");
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cells.len(), wrong.join("\n"));
}

#[test]
fn the_keyword_table_is_the_copys() {
    let table: Vec<Vec<String>> = rows(SPEC_EXAMPLES).into_iter().filter(|r| r[0] == "color-keyword").collect();
    assert_eq!(table.len(), 147);
    assert_eq!(KEYWORDS.len(), table.len());
    for (row, (name, rgb)) in table.iter().zip(KEYWORDS.iter()) {
        assert_eq!(&row[3], name, "the table's order");
        // the table's value is itself an rgb() colour: read it with the crate
        assert_eq!(parse_color(&row[4]).map(|c| c.value.to_rgb8()), Ok(*rgb), "{name}");
        assert_eq!(parse_color(name).map(|c| c.value), Ok(Color::Keyword { name, rgb: *rgb }));
    }
}
