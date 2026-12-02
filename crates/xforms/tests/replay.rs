//! The trace replay (cl plan-0240): every script of corpus/xforms/scripts
//! run through this crate from the CL side's form text and IR
//! (corpus/xforms/cl, tools/xforms-trace.sh cl), its trace compared with
//! the CL oracle's line by line. Each differing line is a cell; the test
//! names the script and the first line that differs. No cell is booked as a
//! known CL divergence: the last, x-06-nel-frames (decision 422: NEL and LINE
//! SEPARATOR written &#133; / &#8232; in frames), went when CL's scene-escape
//! took them (cl main ed2d9d06) and the CL side was re-recorded (cl
//! plan-0247).

use std::path::PathBuf;

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/xforms")
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a directory listed: a page has no file system to list (cl plan-0559, tools/green.sh js)")]
fn every_script_traces_as_the_oracle_does() {
    let mut scripts: Vec<PathBuf> = std::fs::read_dir(corpus().join("scripts")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "script")).collect();
    scripts.sort();
    assert!(scripts.len() >= 53, "the corpus's scripts");
    let mut diverged = Vec::new();
    for s in &scripts {
        let name = s.file_stem().unwrap().to_str().unwrap();
        let cl = corpus().join("cl");
        let read = |ext: &str| xdm::host::read_text(cl.join(format!("{name}.{ext}"))).unwrap();
        let ours = weft_xforms::trace::run_script(&read("form.xml"), &read("ir.xml"), &xdm::host::read_text(s).unwrap());
        let theirs = read("trace");
        if ours != theirs {
            let (o, t): (Vec<&str>, Vec<&str>) = (ours.lines().collect(), theirs.lines().collect());
            let at = o.iter().zip(&t).position(|(a, b)| a != b).unwrap_or(o.len().min(t.len()));
            diverged.push(format!("{name}: line {}\n  rust {:?}\n  cl   {:?}", at + 1, o.get(at), t.get(at)));
        }
    }
    println!("REPLAY {} scripts, {} identical, {} diverged", scripts.len(), scripts.len() - diverged.len(), diverged.len());
    for d in &diverged {
        println!("DIVERGED {d}");
    }
    assert!(diverged.is_empty(), "{} of {} scripts diverge from the CL oracle:\n{}", diverged.len(), scripts.len(), diverged.join("\n"));
}

/// A script's `language 4.0' line (cl plan-0342) asks for the form read
/// under XPath 4.0, as the oracle's :EXPRESSION-PROFILE :XPATH-4.0: x-18's
/// recorded form runs under it, and the same form and steps without it
/// (x-19) are read under 3.1 and halt with the form's compute exception.
#[test]
fn the_language_line_asks_for_xpath_4_0() {
    use weft_xforms::trace::{run_script, script_language, script_steps};
    use weft_xforms::Generation;
    assert_eq!(script_language("# a comment\nlanguage 4.0\nform f.xhtml\neval 1"), Generation::Xpath40);
    assert_eq!(script_language("form f.xhtml\neval 1"), Generation::Xpath31);
    assert_eq!(script_steps("language 4.0\nform f.xhtml\neval 1"), vec!["eval 1".to_string()]);
    let cl = corpus().join("cl");
    let read = |p: PathBuf| xdm::host::read_text(p).unwrap();
    let (source, ir) = (read(cl.join("x-18-xpath40-binds.form.xml")), read(cl.join("x-18-xpath40-binds.ir.xml")));
    let script = read(corpus().join("scripts/x-18-xpath40-binds.script"));
    let init = |s: &str| run_script(&source, &ir, s).lines().nth(1).unwrap().to_string();
    assert_eq!(init(&script), "= ok");
    assert_eq!(init(&script.replacen("language 4.0\n", "", 1)), "= fatal xforms-compute-exception");
}
