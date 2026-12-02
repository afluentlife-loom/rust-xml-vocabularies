//! Decision 405's acceptance test: the frames this crate produces for the
//! golden scripts — plan-0250's node-graph script and the address trace —
//! are corpus/xforms/golden-frames.txt (the cl tree's
//! docs/investigations/plan-0250/golden-frames.txt) byte for byte. Since cl
//! c0f69a12 (plan-0254 H8, mirrored by cl plan-0317) a control's or group's
//! item carries its label as s:label: 47 attributes and 4 sets, and with
//! them taken out the frames are plan-0250's own, dc9d533a…b304.

use std::path::PathBuf;

const GOLDEN_SHA256: &str = "1fed7e5dad839c90ea9e9e21a5323192d8ee0033e62c1e182a17d8b8fda99b23";

/// plan-0250's frames, before s:label.
const UNLABELLED_SHA256: &str = "dc9d533a827ab5148853f4e6d70b013fca378294d8d73871ea02207e9263b304";

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/xforms")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn frames(name: &str) -> Vec<String> {
    let read = |p: PathBuf| xdm::host::read_text(p).unwrap();
    let cl = corpus().join("cl");
    let trace = weft_xforms::trace::run_script(&read(cl.join(format!("{name}.form.xml"))), &read(cl.join(format!("{name}.ir.xml"))), &read(corpus().join(format!("scripts/{name}.script"))));
    trace.lines().filter_map(|l| l.strip_prefix("f ")).map(str::to_string).collect()
}

#[test]
fn the_golden_file_is_the_one_decision_405_names() {
    let golden = xdm::host::read(corpus().join("golden-frames.txt")).unwrap();
    assert_eq!(hex(&weft_xforms::hash::digest("SHA-256", &golden).unwrap()), GOLDEN_SHA256);
}

/// The golden scripts' frames as this crate produces them, one per line.
fn rust_frames() -> String {
    let mut text = String::new();
    for f in frames("graph").into_iter().chain(frames("address")) {
        text.push_str(&f);
        text.push('\n');
    }
    text
}

/// TEXT without s:label: its attributes, and the sets of it (cl XSC6's
/// XSC6-STRIP-LABELS). (attributes, sets) taken out are counted.
fn strip_labels(text: &str) -> (String, usize, usize) {
    let (mut out, mut rest, mut attributes, mut sets) = (String::new(), text, 0, 0);
    loop {
        let attribute = rest.find(" s:label=\"");
        let set = rest.find("\" name=\"s:label\" value=\"").map(|k| rest[..k].rfind("<set id=\"").unwrap());
        let (at, end) = match (attribute, set) {
            (Some(a), s) if s.is_none_or(|s| a < s) => {
                attributes += 1;
                (a, a + 10 + rest[a + 10..].find('"').unwrap() + 1)
            }
            (_, Some(s)) => {
                sets += 1;
                (s, s + rest[s..].find("\"/>").unwrap() + 3)
            }
            _ => break,
        };
        out.push_str(&rest[..at]);
        rest = &rest[end..];
    }
    out.push_str(rest);
    (out, attributes, sets)
}

#[test]
fn rust_frames_are_the_golden_frames_byte_for_byte() {
    let text = rust_frames();
    let golden = xdm::host::read_text(corpus().join("golden-frames.txt")).unwrap();
    if text != golden {
        let at = text.lines().zip(golden.lines()).position(|(a, b)| a != b);
        panic!("the frames differ from golden-frames.txt at frame {:?}:\n  rust {:?}\n  gold {:?}", at.map(|i| i + 1), at.and_then(|i| text.lines().nth(i)), at.and_then(|i| golden.lines().nth(i)));
    }
    assert_eq!(hex(&weft_xforms::hash::digest("SHA-256", text.as_bytes()).unwrap()), GOLDEN_SHA256);
}

/// cl plan-0254 H8: the Rust frames with s:label taken out are plan-0250's,
/// byte for byte — s:label is all that moved.
#[test]
fn rust_frames_without_s_label_are_plan_0250s_byte_for_byte() {
    let (text, attributes, sets) = strip_labels(&rust_frames());
    assert_eq!((attributes, sets), (47, 4), "s:label's attributes and sets");
    assert_eq!(hex(&weft_xforms::hash::digest("SHA-256", text.as_bytes()).unwrap()), UNLABELLED_SHA256);
}

/// Decision 422: NEL and LINE SEPARATOR as character references, in text
/// and in attribute values (no golden frame holds one).
#[test]
fn nel_and_line_separator_are_character_references() {
    use weft_xforms::scene::scene_escape;
    assert_eq!(scene_escape("a\u{85}b\u{2028}c", false), "a&#133;b&#8232;c");
    assert_eq!(scene_escape("a\u{85}b\u{2028}c", true), "a&#133;b&#8232;c");
    assert_eq!(scene_escape("<&>\"\t\n\r", true), "&lt;&amp;&gt;&quot;&#9;&#10;&#13;");
    assert_eq!(scene_escape("<&>\"\t\n\r", false), "&lt;&amp;&gt;\"\t\n&#13;");
}
