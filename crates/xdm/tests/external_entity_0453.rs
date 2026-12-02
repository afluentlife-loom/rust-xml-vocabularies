//! cl plan-0453 (decision 726): the kernel's own file readers behind the
//! external-entity door. `rt::load_document` (xsl:source-document) and
//! `rt::document` (fn:document) read the DOCUMENT from the file system by
//! design; an external entity that document names is read only from what
//! the host supplied ([`weft_xdm::dtd::with_supplied_files`]) or under the host's
//! explicit opt-in ([`weft_xdm::dtd::with_file_system`]), and is otherwise refused
//! by name, FODC0016 — the door cl plan-0442 closed in dtd.rs, which neither
//! reader opens itself. Each cell prints its row (`cargo test -- --nocapture').

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use weft_xdm::arena::TreeArena;
use weft_xdm::rt::{self, Item};
use weft_xdm::{AtomicValue, XdmResult};

/// A directory per TEST under the test target's temporary directory (the
/// tests run in parallel; WASI preview 1 has no std::env::temp_dir, and the
/// wasm runner preopens the host's `/', so this path is readable there too):
/// the entity's text, and a document whose internal subset names it.
fn fixture(test: &str) -> (PathBuf, PathBuf) {
    let pid = if cfg!(target_os = "wasi") { 0 } else { std::process::id() };
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("xdm-0453-{pid}-{test}"));
    std::fs::create_dir_all(&dir).unwrap();
    let ent = dir.join("secret.ent");
    std::fs::write(&ent, "SECRET-ENT").unwrap();
    let doc = dir.join("doc.xml");
    std::fs::write(&doc, "<!DOCTYPE a [<!ENTITY x SYSTEM \"secret.ent\">]><a>&x;</a>").unwrap();
    (doc, ent)
}

/// The row of one read: the document's string value, or the error's code
/// and message.
fn row(label: &str, r: XdmResult<String>) -> Result<String, (String, String)> {
    let r = r.map_err(|e| (e.code.to_string(), e.message.clone()));
    println!("0453 {label}\t{:.160}", format!("{r:?}"));
    r
}

fn refused(r: &Result<String, (String, String)>) -> bool {
    matches!(r, Err((c, m)) if c == "FODC0016" && m.contains("\"secret.ent\""))
}

fn load(doc: &PathBuf) -> XdmResult<String> {
    let arena = TreeArena::new();
    Ok(rt::load_document(doc.to_str().unwrap(), &arena)?.root_ref().string_value())
}

fn document(doc: &PathBuf) -> XdmResult<String> {
    let arena = TreeArena::new();
    let pool = RefCell::new(Vec::new());
    let uris = [Item::Atomic(AtomicValue::string("doc.xml"))];
    let base = doc.parent().unwrap().to_str().unwrap();
    let seq = rt::document(&arena, &pool, &uris, base, |d| d)?;
    match seq.first() {
        Some(Item::Node(n)) => Ok(n.string_value()),
        other => panic!("fn:document answered {other:?}"),
    }
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a fixture written to disk: a page has no file system to write it in (cl plan-0559, tools/green.sh js)")]
fn load_document_reads_an_entity_only_through_the_hosts_door() {
    let (doc, ent) = fixture("load");
    let r = row("load_document", load(&doc));
    assert!(refused(&r), "{r:?}");
    let r = row("load_document with_file_system", weft_xdm::dtd::with_file_system(|| load(&doc)));
    assert_eq!(r, Ok("SECRET-ENT".to_string()));
    let files = HashMap::from([(ent, "SUPPLIED".to_string())]);
    let r = row("load_document with_supplied_files", weft_xdm::dtd::with_supplied_files(files, || load(&doc)));
    assert_eq!(r, Ok("SUPPLIED".to_string()));
    // the opt-in ends with the call
    let r = row("load_document after", load(&doc));
    assert!(refused(&r), "{r:?}");
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a fixture written to disk: a page has no file system to write it in (cl plan-0559, tools/green.sh js)")]
fn fn_document_reads_an_entity_only_through_the_hosts_door() {
    let (doc, ent) = fixture("document");
    let r = row("document", document(&doc));
    assert!(refused(&r), "{r:?}");
    let r = row("document with_file_system", weft_xdm::dtd::with_file_system(|| document(&doc)));
    assert_eq!(r, Ok("SECRET-ENT".to_string()));
    let files = HashMap::from([(ent, "SUPPLIED".to_string())]);
    let r = row("document with_supplied_files", weft_xdm::dtd::with_supplied_files(files, || document(&doc)));
    assert_eq!(r, Ok("SUPPLIED".to_string()));
}
