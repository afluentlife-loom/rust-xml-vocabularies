//! fn:document (XSLT 3.0 §20.1) resolves a URI that came from a NODE
//! "against the base URI of the node that contained it", a string's against
//! the static base. Until 2026-09-23 the kernel had no base URIs at all —
//! `Document::base_uri` existed and nothing set it — and resolved everything
//! against the stylesheet's directory, which made XSLT30TS document-1102's
//! empty `<a/>` open the directory itself. The engine had the same bug one
//! step earlier (its argument convention atomized the node away); both are
//! fixed, and SaxonJ-HE 13.0 and the catalogue agree on resolve-uri-011.

use std::cell::RefCell;
use weft_xdm::arena::TreeArena;
use weft_xdm::rt::{self, Item};
use weft_xdm::{Document, NodeKind};

// One directory per TEST: the tests run in parallel, and a shared one let a
// test read src.xml while the other was rewriting it (truncated: a parse error).
fn files(test: &str) -> std::path::PathBuf {
    // the test target's temp directory, and the process id where there is one
    // (WASI preview 1 has neither std::env::temp_dir nor a process id; cl
    // plan-0234)
    let pid = if cfg!(target_os = "wasi") { 0 } else { std::process::id() };
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("xdm-document-base-{pid}-{test}"));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("src.xml"), "<doc><a>sub/b.xml</a><e/></doc>").unwrap();
    std::fs::write(dir.join("sub/b.xml"), "<r><f>c.xml</f></r>").unwrap();
    std::fs::write(dir.join("sub/c.xml"), "<r><body>found</body></r>").unwrap();
    dir
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a fixture written to disk: a page has no file system to write it in (cl plan-0559, tools/green.sh js)")]
fn a_nodes_uri_resolves_against_the_nodes_document() {
    let dir = files("node-uri");
    let src_path = dir.join("src.xml").to_string_lossy().into_owned();
    let arena = TreeArena::new();
    let pool = RefCell::new(Vec::new());
    let src = arena.alloc(Document::parse_at(&std::fs::read_to_string(&src_path).unwrap(), &src_path).unwrap());
    let doc_el = src.root_ref().children().next().unwrap();
    let a = doc_el.children().next().unwrap();
    // A static base where none of these files is: only the node's base finds them.
    let nowhere = "/nonexistent/static/base";
    let b = rt::document(&arena, &pool, &[Item::Node(a)], nowhere, |d| d).expect("sub/b.xml via src.xml's base");
    let Item::Node(b_root) = &b[0] else { panic!() };
    let f = b_root.children().next().unwrap().children().next().unwrap();
    let c = rt::document(&arena, &pool, &[Item::Node(f)], nowhere, |d| d).expect("c.xml via sub/b.xml's base");
    let Item::Node(c_root) = &c[0] else { panic!() };
    assert_eq!(c_root.string_value(), "found");

    // A STRING has no node to take a base from: the static base, and it is nowhere.
    let s = vec![Item::Atomic(weft_xdm::AtomicValue::String("sub/c.xml".into(), weft_xdm::value::StrType::Str))];
    assert_eq!(rt::document(&arena, &pool, &s, nowhere, |d| d).unwrap_err().code.to_string(), "FODC0002");
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a fixture written to disk: a page has no file system to write it in (cl plan-0559, tools/green.sh js)")]
fn the_empty_reference_from_a_node_is_its_own_document() {
    let dir = files("empty-ref");
    let src_path = dir.join("src.xml").to_string_lossy().into_owned();
    let arena = TreeArena::new();
    let pool = RefCell::new(Vec::new());
    let src = arena.alloc(Document::parse_at(&std::fs::read_to_string(&src_path).unwrap(), &src_path).unwrap());
    let e = src.root_ref().children().next().unwrap().children().nth(1).unwrap();
    let got = rt::document(&arena, &pool, &[Item::Node(e)], "/nonexistent", |d| d).unwrap();
    let Item::Node(root) = &got[0] else { panic!() };
    assert_eq!(root.kind(), NodeKind::Document);
    assert!(std::ptr::eq(root.document(), src), "the SAME document node, not a re-read");
}
