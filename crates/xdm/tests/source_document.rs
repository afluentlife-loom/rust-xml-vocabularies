//! `xsl:source-document` reads a document at a path and makes it the focus
//! (XSLT 3.0 §18.1). No W3C suite case the Rust tier compiles reaches it
//! yet — `load_document` appears zero times in the generated crate — so the
//! contract is held here: the tree read is navigable, it lives in the
//! arena for the transform's extent, and an unreadable or unparsable file
//! is FODC0002, the code the engine's own document reading uses.

use std::io::Write;

use weft_xdm::arena::TreeArena;
use weft_xdm::rt;

fn temp_file(name: &str, content: &str) -> std::path::PathBuf {
    // the test target's temp directory (cargo's CARGO_TARGET_TMPDIR), which a
    // wasm32-wasip1 run under node's WASI reaches too: std::env::temp_dir
    // is not supported there (cl plan-0234)
    let mut path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    path.push(format!("xdm-source-document-{name}.xml"));
    let mut f = std::fs::File::create(&path).expect("create");
    f.write_all(content.as_bytes()).expect("write");
    path
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a fixture written to disk: a page has no file system to write it in (cl plan-0559, tools/green.sh js)")]
fn a_document_is_read_into_the_arena_and_navigable() {
    let path = temp_file("ok", "<r><a>one</a><a>two</a></r>");
    let arena = TreeArena::new();
    let doc = rt::load_document(path.to_str().unwrap(), &arena).expect("read");
    let root = doc.root_ref();
    let names: Vec<String> = root
        .descendants()
        .into_iter()
        .filter(|n| n.kind() == weft_xdm::NodeKind::Element)
        .map(|n| n.name().unwrap().local.to_string())
        .collect();
    assert_eq!(names, vec!["r", "a", "a"]);
    assert_eq!(root.string_value(), "onetwo");
    // It is in the arena, like a temporary tree.
    assert_eq!(arena.len(), 1);
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a fixture written to disk: a page has no file system to write it in (cl plan-0559, tools/green.sh js)")]
fn an_unreadable_or_unparsable_document_is_fodc0002() {
    let arena = TreeArena::new();
    let missing = rt::load_document("/no/such/file-xdm-test.xml", &arena);
    assert_eq!(missing.unwrap_err().code, "FODC0002");
    let path = temp_file("bad", "<r><a></r>");
    let bad = rt::load_document(path.to_str().unwrap(), &arena);
    assert_eq!(bad.unwrap_err().code, "FODC0002");
}
