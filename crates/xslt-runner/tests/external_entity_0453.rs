//! cl plan-0453 (decision 726): the stylesheet runner's source behind the
//! external-entity door. `run_file' / `run_file_with' read the SOURCE from
//! the file system by design; an external entity it names is read only from
//! what the host supplied (xdm::dtd::with_supplied_files) or under the
//! host's explicit opt-in (xdm::dtd::with_file_system), and is otherwise
//! refused by name, FODC0016 — the door cl plan-0442 closed in xdm's dtd.rs,
//! which the runner does not open itself. Each cell prints its row
//! (`cargo test -- --nocapture').

use std::collections::HashMap;
use std::path::PathBuf;
use xdm::builder::Builder;
use xdm::serialize::SerializationParams;
use xdm::{Document, XdmResult};

/// A transform that writes its source's string value: what the runner read.
fn string_value<'d>(doc: &'d Document, out: &mut Builder, _: &mut SerializationParams) -> XdmResult<()> {
    out.text(&doc.root_ref().string_value());
    Ok(())
}

/// A directory under the test target's temporary directory (readable on
/// wasm32-wasip1 too: the runner preopens the host's `/'): the entity's text
/// and a source whose internal subset names it.
fn fixture() -> (PathBuf, PathBuf) {
    let pid = if cfg!(target_os = "wasi") { 0 } else { std::process::id() };
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("xslt-runner-0453-{pid}"));
    std::fs::create_dir_all(&dir).unwrap();
    let ent = dir.join("secret.ent");
    std::fs::write(&ent, "SECRET-ENT").unwrap();
    let src = dir.join("source.xml");
    std::fs::write(&src, "<!DOCTYPE a [<!ENTITY x SYSTEM \"secret.ent\">]><a>&x;</a>").unwrap();
    (src, ent)
}

fn row(label: &str, r: XdmResult<String>) -> Result<String, (String, String)> {
    let r = r.map_err(|e| (e.code.to_string(), e.message.clone()));
    println!("0453 {label}\t{:.160}", format!("{r:?}"));
    r
}

fn refused(r: &Result<String, (String, String)>) -> bool {
    matches!(r, Err((c, m)) if c == "FODC0016" && m.contains("\"secret.ent\""))
}

fn read(r: &Result<String, (String, String)>, text: &str) -> bool {
    matches!(r, Ok(s) if s.contains(text))
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a fixture written to disk: a page has no file system to write it in (cl plan-0559, tools/green.sh js)")]
fn the_runners_source_reads_an_entity_only_through_the_hosts_door() {
    let (src, ent) = fixture();
    let path = src.to_str().unwrap();
    let params = SerializationParams::default();
    let run = || weft_xslt_runner::run_file(string_value, &params, path);
    let r = row("run_file", run());
    assert!(refused(&r), "{r:?}");
    let r = row("run_file with_file_system", xdm::dtd::with_file_system(run));
    assert!(read(&r, "SECRET-ENT"), "{r:?}");
    // the host supplies the entity at the path the source resolves it to
    let supplied = PathBuf::from(std::fs::canonicalize(&src).unwrap()).with_file_name("secret.ent");
    let files = HashMap::from([(supplied, "SUPPLIED".to_string()), (ent, "SUPPLIED".to_string())]);
    let r = row("run_file with_supplied_files", xdm::dtd::with_supplied_files(files, run));
    assert!(read(&r, "SUPPLIED"), "{r:?}");
    // a source with no base URI (run_file_with ... false): a relative SYSTEM
    // identifier has nothing to resolve against, so no door is asked and no
    // file read, opened or not — refused by name, FODC0002 naming it and
    // saying there is no base (dtd.rs resolve_system; cl plan-0460, decision
    // 737: until then quick-xml's `unrecognized entity')
    let unlocated = || weft_xslt_runner::run_file_with(string_value, &params, path, false);
    for (label, r) in [("unlocated", unlocated()), ("unlocated with_file_system", xdm::dtd::with_file_system(unlocated))] {
        let r = row(&format!("run_file_with {label}"), r);
        assert!(
            matches!(&r, Err((c, m)) if c == "FODC0002" && m.contains("\"secret.ent\"") && m.contains("no base URI")),
            "{r:?}"
        );
    }
}
