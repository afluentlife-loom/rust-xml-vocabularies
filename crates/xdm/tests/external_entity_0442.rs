//! cl plan-0442 (decision 716): the external-entity door. A document's DTD
//! resolves no SYSTEM identifier its host did not supply
//! ([`weft_xdm::dtd::with_supplied_files`]) unless the host opened the file
//! system for the call ([`weft_xdm::dtd::with_file_system`]); an unsupplied one
//! is refused by name, FODC0016, as the CL engine's DOM:PARSE-XML refuses
//! one its caller did not grant (DOM:*TRUST-EXTERNAL*). Entity expansion is
//! capped as the CL scanner caps it, max(1 MiB, 16 x the input), by its name
//! `entity expansion exceeds budget'. Each cell prints its row
//! (`cargo test -- --nocapture'); cl plan-0433's cells xxe, xxe-text and
//! entity-expansion-10^6 (s1-port.txt) among them.

use std::collections::HashMap;
use std::path::PathBuf;
use weft_xdm::Document;

/// A fixture directory of this test's own under the system's temporary
/// directory: an entity's text and a DTD declaring an entity — written only
/// by the cell that opens the file system (a refusal touches no file, so
/// the others run where there is none to write, on wasm32-wasip1).
fn fixture() -> PathBuf {
    if cfg!(target_family = "wasm") {
        // std::env::temp_dir panics there (wasm32-wasip1, and a page's
        // wasm32-unknown-unknown; cl plan-0559): a path no cell reads
        PathBuf::from("/xdm-0442")
    } else {
        std::env::temp_dir().join(format!("xdm-0442-{}", std::process::id()))
    }
}

fn write_fixture(dir: &PathBuf) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("secret.ent"), "SECRET-ENT").unwrap();
    std::fs::write(dir.join("secret.dtd"), "<!ENTITY s \"SECRET-DTD\">").unwrap();
}

/// The cell's row: the document element's string value, or the error's
/// code and message.
fn cell(label: &str, xml: &str) -> Result<String, (String, String)> {
    let t = weft_xdm::host::elapsed();
    let r = Document::parse(xml).map(|d| d.root_ref().string_value()).map_err(|e| (e.code.clone(), e.message.clone()));
    println!("0442 {label}\t{:.140}\t{} ms", format!("{r:?}"), weft_xdm::host::elapsed().since(t).as_millis());
    r
}

fn refused(r: &Result<String, (String, String)>, code: &str, words: &str) -> bool {
    matches!(r, Err((c, m)) if c == code && m.contains(words))
}

#[test]
fn an_unsupplied_system_identifier_is_refused_by_name() {
    let dir = fixture();
    let ent = dir.join("secret.ent");
    let dtd = dir.join("secret.dtd");
    // cl plan-0433's xxe: an external entity naming a host file
    let r = cell("xxe", r#"<!DOCTYPE a [<!ENTITY x SYSTEM "file:///etc/hosts">]><a>&x;</a>"#);
    assert!(refused(&r, "FODC0016", "\"hosts\""), "{r:?}");
    let r = cell("xxe-path", &format!(r#"<!DOCTYPE a [<!ENTITY x SYSTEM "{}">]><a>&x;</a>"#, ent.display()));
    assert!(refused(&r, "FODC0016", "\"secret.ent\""), "{r:?}");
    let r = cell("external-subset", &format!(r#"<!DOCTYPE a SYSTEM "{}"><a>&s;</a>"#, dtd.display()));
    assert!(refused(&r, "FODC0016", "\"secret.dtd\""), "{r:?}");
    let r = cell("external-subset-unreferenced", &format!(r#"<!DOCTYPE a SYSTEM "{}"><a>t</a>"#, dtd.display()));
    assert!(refused(&r, "FODC0016", "\"secret.dtd\""), "{r:?}");
    let r = cell("external-pe", &format!(r#"<!DOCTYPE a [<!ENTITY % p SYSTEM "{}"> %p;]><a>&s;</a>"#, dtd.display()));
    assert!(refused(&r, "FODC0016", "\"secret.dtd\""), "{r:?}");
    // declared and never referenced: not required, as in CL (X5)
    let r = cell("declared-unreferenced", r#"<!DOCTYPE a [<!ENTITY x SYSTEM "file:///etc/hosts">]><a>t</a>"#);
    assert_eq!(r, Ok("t".to_string()));
    // a non-local system identifier is never fetched, whatever the host:
    // the XHTML DOCTYPE parses (CL's X10)
    let r = cell(
        "http-doctype",
        r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Strict//EN" "http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd"><html>t</html>"#,
    );
    assert_eq!(r, Ok("t".to_string()));
}

#[test]
fn the_host_supplies_the_text() {
    let ent = fixture().join("secret.ent");
    let xml = format!(r#"<!DOCTYPE a [<!ENTITY x SYSTEM "{}">]><a>&x;</a>"#, ent.display());
    // supplied: the host's text, never the file's
    let files = HashMap::from([(ent, "SUPPLIED".to_string())]);
    let r = weft_xdm::dtd::with_supplied_files(files, || cell("supplied", &xml));
    assert_eq!(r, Ok("SUPPLIED".to_string()));
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "a fixture file: WASI preview 1 under node has no directory to write it in (cl plan-0234, tools/green.sh wasm)")]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a fixture written to disk: a page has no file system to write it in (cl plan-0559, tools/green.sh js)")]
fn the_host_opens_the_file_system() {
    let dir = fixture();
    write_fixture(&dir);
    let ent = dir.join("secret.ent");
    let xml = format!(r#"<!DOCTYPE a [<!ENTITY x SYSTEM "{}">]><a>&x;</a>"#, ent.display());
    // the file system opened by the host, explicitly: the file's text
    let r = weft_xdm::dtd::with_file_system(|| cell("file-system-opened", &xml));
    assert_eq!(r, Ok("SECRET-ENT".to_string()));
    // and closed again after the call
    let r = cell("file-system-closed-after", &xml);
    assert!(refused(&r, "FODC0016", "\"secret.ent\""), "{r:?}");
}

/// LEVELS levels of ten references each: 10^LEVELS expansions of `lol'.
fn laughs(levels: usize) -> String {
    let mut dtd = String::from("<!ENTITY l0 \"lol\">");
    for i in 1..=levels {
        dtd.push_str(&format!("<!ENTITY l{i} \"{}\">", format!("&l{};", i - 1).repeat(10)));
    }
    format!("<!DOCTYPE a [{dtd}]><a>&l{levels};</a>")
}

#[test]
fn entity_expansion_is_capped_by_name() {
    for levels in [3, 4, 5] {
        let r = cell(&format!("laughs-10^{levels}"), &laughs(levels));
        assert_eq!(r.map(|s| s.len()), Ok(3 * 10usize.pow(levels as u32)));
    }
    // cl plan-0433's entity-expansion-10^6, and the billion
    for levels in [6, 9] {
        let r = cell(&format!("laughs-10^{levels}"), &laughs(levels));
        assert!(refused(&r, "FODC0002", "entity expansion exceeds budget"), "{r:?}");
    }
}
