//! Path data (cl plan-0239): the hand cells, the CL generator's own reading
//! of every input, the copy's examples, and the typed segments.

mod common;

use common::{rows, PATH_CELLS, PATH_ORACLE, SPEC_EXAMPLES};
use weft_svg_syntax::path::spine;
use weft_svg_syntax::{parse_path, Segment};

#[test]
fn hand_cells() {
    let cells = rows(PATH_CELLS);
    assert!(cells.len() >= 40, "{} cells", cells.len());
    let bad: Vec<String> = cells
        .iter()
        .filter(|c| spine(&c[0]) != c[1])
        .map(|c| format!("{:?}: got {:?}, want {:?} ({})", c[0], spine(&c[0]), c[1], c[2]))
        .collect();
    assert!(bad.is_empty(), "{} of {} cells:\n{}", bad.len(), cells.len(), bad.join("\n"));
}

/// The generated loops against the grammar as written: the CL generator's
/// PARSE (recursion and all, longest-match) of every example and cell.
#[test]
fn the_generators_reading() {
    let oracle = rows(PATH_ORACLE);
    assert!(oracle.len() >= 50, "{} rows", oracle.len());
    let bad: Vec<String> = oracle
        .iter()
        .filter(|r| spine(&r[1]) != r[2])
        .map(|r| format!("{} {:?}: rust {:?}, cl {:?}", r[0], r[1], spine(&r[1]), r[2]))
        .collect();
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), oracle.len(), bad.join("\n"));
}

/// The known-bad reading: a PEG's ordered choice, which the oracle's fourth
/// column holds, disagrees with §8.3.9's own examples.
#[test]
fn first_match_is_not_the_grammar() {
    let oracle = rows(PATH_ORACLE);
    let first = |input: &str| oracle.iter().find(|r| r[1] == input).map(|r| r[3].clone()).unwrap();
    assert_eq!(first("M 100-200"), "M(1 0) |4");
    assert_eq!(first("M 0.6.5"), "M(0 .6) |5");
    assert_eq!(spine("M 100-200"), "M(100 -200) |9");
}

#[test]
fn every_example_path_reads_whole() {
    let paths: Vec<Vec<String>> = rows(SPEC_EXAMPLES).into_iter().filter(|r| r[0] == "path").collect();
    assert!(paths.len() >= 10, "{} d values", paths.len());
    for r in &paths {
        let p = parse_path(&r[4]);
        assert_eq!(p.error, None, "{}:{} d={:?}", r[1], r[2], r[4]);
        assert!(!p.segments.is_empty(), "{}:{}", r[1], r[2]);
    }
}

#[test]
fn implicit_commands_follow_the_moveto() {
    let p = parse_path("M 10 10 20 20 m 1 2 3 4");
    assert_eq!(
        p.segments,
        vec![
            Segment::MoveTo { relative: false, x: 10.0, y: 10.0 },
            Segment::LineTo { relative: false, x: 20.0, y: 20.0, implicit: true },
            Segment::MoveTo { relative: true, x: 1.0, y: 2.0 },
            Segment::LineTo { relative: true, x: 3.0, y: 4.0, implicit: true },
        ]
    );
    assert_eq!(p.error, None);
}

#[test]
fn numbers_and_flags_are_typed() {
    let p = parse_path("M1e-3,2E+2 a25,25 -30 0,1 50,-25 H.5 v-.5");
    assert_eq!(p.segments[0], Segment::MoveTo { relative: false, x: 0.001, y: 200.0 });
    assert_eq!(
        p.segments[1],
        Segment::Arc { relative: true, rx: 25.0, ry: 25.0, x_axis_rotation: -30.0, large_arc: false, sweep: true, x: 50.0, y: -25.0 }
    );
    assert_eq!(p.segments[2], Segment::HorizontalLineTo { relative: false, x: 0.5 });
    assert_eq!(p.segments[3], Segment::VerticalLineTo { relative: true, y: -0.5 });
    let flags = parse_path("M0 0a1 1 0 0110 10");
    assert_eq!(
        flags.segments[1],
        Segment::Arc { relative: true, rx: 1.0, ry: 1.0, x_axis_rotation: 0.0, large_arc: false, sweep: true, x: 10.0, y: 10.0 }
    );
}

/// F.5's own example: "for the path data string 'M 10,10 L 20,20,30' ...
/// The user agent is required to draw the line from (10,10) to (20,20)".
#[test]
fn f5_renders_up_to_the_error() {
    let p = parse_path("M 10,10 L 20,20,30");
    assert_eq!(
        p.segments,
        vec![
            Segment::MoveTo { relative: false, x: 10.0, y: 10.0 },
            Segment::LineTo { relative: false, x: 20.0, y: 20.0, implicit: false },
        ]
    );
    assert_eq!(p.error, Some(15));
    // "This is not an error, instead it disables rendering of the path."
    assert_eq!(parse_path(""), weft_svg_syntax::PathData { segments: vec![], error: None });
    assert_eq!(parse_path("L 1 1").error, Some(0));
}

#[test]
fn end_points_take_the_first_m_as_absolute() {
    // §8.3.2: a first relative moveto is absolute; its implicit linetos stay relative
    let p = parse_path("m 10 10 5 5 l 1 1 z h 2");
    assert_eq!(p.end_points(), vec![(10.0, 10.0), (15.0, 15.0), (16.0, 16.0), (10.0, 10.0), (12.0, 10.0)]);
}

/// The scene's ink (scene-delta.rnc: "one coordinate pair per sample (M then
/// L)"): a long stroke reads in one pass, no recursion growing with it.
#[test]
fn a_long_stroke() {
    let mut d = String::from("M0,0 L");
    for i in 1..=20_000 {
        d.push_str(&format!(" {}.25,{}", i, -i));
    }
    let p = parse_path(&d);
    assert_eq!(p.error, None);
    assert_eq!(p.segments.len(), 20_001);
    assert_eq!(p.segments[20_000], Segment::LineTo { relative: false, x: 20_000.25, y: -20_000.0, implicit: false });
}

/// Decision 427: a non-finite number (an overflow) is a path-data error at
/// the segment holding it, the segments before it kept (F.5), the error the
/// number's offset; the grammar, and so the spine, unchanged.
#[test]
fn non_finite_numbers_are_path_data_errors() {
    let m = Segment::MoveTo { relative: false, x: 0.0, y: 0.0 };
    for (d, kept, at) in [
        ("M1e400 0", vec![], 1),
        ("M0 0 L1e400 0", vec![m], 6),
        ("M0 0 -1e400 0", vec![m], 5),
        ("M0 0 a1e400 1 0 0 1 2 2", vec![m], 6),
        ("M0 0 C1 1 2 2 3 1e999", vec![m], 16),
    ] {
        assert_eq!(parse_path(d), weft_svg_syntax::PathData { segments: kept, error: Some(at) }, "{d:?}");
    }
    let p = parse_path("M 10 10 L 20 20 1e400 5");
    assert_eq!(p.segments.len(), 2);
    assert_eq!(p.segments[1], Segment::LineTo { relative: false, x: 20.0, y: 20.0, implicit: false });
    assert_eq!(p.error, Some(16));
    assert_eq!(spine("M 10 10 L 20 20 1e400 5"), "M(10 10) L(20 20 1e400 5) |23");
    // finite: the largest, and an underflow (0)
    assert_eq!(parse_path("M1e308 0").error, None);
    assert_eq!(parse_path("M1e-400 0").segments, vec![m]);
}

/// Decision 426: a radius of 0 is read (what it draws, F.6.2's and SVG 2
/// §9.5.1's straight line, is the renderer's); a negative one is a path-data
/// error at its command (SVG 1.1 §8.3.9: nonnegative-number).
#[test]
fn a_zero_radius_is_read_a_negative_one_is_not() {
    let p = parse_path("M0 0a0 1 0 0 1 2 2");
    assert_eq!(p.error, None);
    assert_eq!(p.segments[1], Segment::Arc { relative: true, rx: 0.0, ry: 1.0, x_axis_rotation: 0.0, large_arc: false, sweep: true, x: 2.0, y: 2.0 });
    let p = parse_path("M0 0a-1 1 0 0 1 2 2");
    assert_eq!((p.segments.len(), p.error), (1, Some(4)));
}
