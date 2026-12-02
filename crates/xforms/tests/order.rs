//! plan-0254's ORDER set in Rust (cl plan-0304): plan-0250's 22 golden
//! frames hold neither `before' nor `move', so a producer or a player with
//! child order wrong passes all 22. The set (the cl tree's
//! docs/investigations/plan-0254/, made by s1-golden-folds.lisp):
//!
//! - golden-order-frames.txt: six producer frames of XSC1's graph with its
//!   trigger inserting at position 1 (corpus/xforms/scripts/graph-first),
//!   so inserts carry `before'; then four hand-written frames that `move',
//!   which no XForms 1.1 producer emits (no action reorders nodes);
//! - golden-order-folds.txt and golden-folds.txt: the tree a player holds
//!   after each order frame and each of the 22 golden frames, as one SVG
//!   document in the note's §4.3 byte rules (XSC1's player, the oracle).
//!
//! This crate's producer must give the six byte for byte, and the fold
//! below — a player, as XSC1's is, for the test only — the 32 folds.

use std::collections::HashMap;
use std::path::PathBuf;
use weft_xforms::dom::XDoc;
use weft_xforms::scene::{scene_escape, SCENE_NS, SVG_NS};

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/xforms")
}

fn read(name: &str) -> String {
    xdm::host::read_text(corpus().join(name)).unwrap()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The cl tree's plan-0254 files, as s1-golden-folds.lisp printed them
/// (with s:label since cl c0f69a12, plan-0254 H8).
const ORDER_FRAMES_SHA256: &str = "44fafb5b71a686795402d27d24deb3b1309adb8d2becad71052903316c9ab183";
const ORDER_FOLDS_SHA256: &str = "fdd8781829a264a42e9d223ca00a58e0a44bdaf6fd7a89f71bcde2c5081dbb1d";
const FOLDS_SHA256: &str = "f23eb62e5b536513b6f9eea412bf250707492578a6d5912ff688637db283df4f";

/// A player's tree: id -> (parent, tag, attributes by qualified name, text),
/// and id -> its children in order (XSC1-PLAYER).
#[derive(Default)]
struct Player {
    nodes: HashMap<String, (Option<String>, String, Vec<(String, String)>, String)>,
    kids: HashMap<String, Vec<String>>,
}

impl Player {
    /// XSC1-PLACE: ID among PARENT's children, before BEFORE when it is one.
    fn place(&mut self, parent: &str, id: &str, before: Option<String>) {
        let list = self.kids.entry(parent.to_string()).or_default();
        list.retain(|c| c != id);
        match before.and_then(|b| list.iter().position(|c| *c == b)) {
            Some(p) => list.insert(p, id.to_string()),
            None => list.push(id.to_string()),
        }
    }

    fn drop(&mut self, id: &str) {
        for c in self.kids.remove(id).unwrap_or_default() {
            self.drop(&c);
        }
        self.nodes.remove(id);
    }

    /// XSC1-APPLY: FRAME's ops, in order.
    fn apply(&mut self, frame: &str) {
        let doc = XDoc::parse(frame).unwrap();
        let root = doc.root_element().unwrap();
        for op in doc.element_children(root) {
            let id = doc.attr(op, "id").unwrap_or_default();
            match doc.name(op).as_str() {
                "insert" => {
                    let e = doc.element_children(op)[0];
                    let sid = doc.attr_ns(e, "id", SCENE_NS).unwrap();
                    let mut attrs: Vec<(String, String)> = doc
                        .node(e)
                        .attributes()
                        .filter_map(|a| {
                            let q = a.name()?;
                            let s = q.namespace.as_deref() == Some(SCENE_NS);
                            (!(s && &*q.local == "id")).then(|| (if s { format!("s:{}", q.local) } else { q.local.to_string() }, a.string_value()))
                        })
                        .collect();
                    attrs.sort();
                    let parent = doc.attr(op, "parent");
                    self.nodes.insert(sid.clone(), (parent.clone(), doc.name(e), attrs, doc.string_value(e)));
                    if let Some(p) = parent {
                        self.place(&p, &sid, doc.attr(op, "before"));
                    }
                }
                "remove" => {
                    let p = self.nodes.get(&id).and_then(|n| n.0.clone());
                    self.drop(&id);
                    if let Some(p) = p {
                        self.kids.entry(p).or_default().retain(|c| *c != id);
                    }
                }
                "move" => {
                    let new = doc.attr(op, "parent").unwrap();
                    if let Some(old) = self.nodes.get(&id).and_then(|n| n.0.clone()) {
                        self.kids.entry(old).or_default().retain(|c| *c != id);
                    }
                    self.nodes.get_mut(&id).unwrap().0 = Some(new.clone());
                    self.place(&new, &id, doc.attr(op, "before"));
                }
                "set" => {
                    let (q, v) = (doc.attr(op, "name").unwrap(), doc.attr(op, "value"));
                    let attrs = &mut self.nodes.get_mut(&id).unwrap().2;
                    attrs.retain(|(k, _)| *k != q);
                    if let Some(v) = v {
                        attrs.push((q, v));
                    }
                    attrs.sort();
                }
                "content" => self.nodes.get_mut(&id).unwrap().3 = doc.string_value(op),
                other => panic!("an op no frame has: {other}"),
            }
        }
    }

    /// S1-FOLD-TEXT: the tree from "scene" in §4.3's byte rules, nested.
    fn fold(&self) -> String {
        fn w(p: &Player, id: &str, root: bool, o: &mut String) {
            let (_, tag, attrs, text) = &p.nodes[id];
            o.push_str(&format!("<svg:{tag}"));
            if root {
                o.push_str(&format!(" xmlns:s=\"{SCENE_NS}\" xmlns:svg=\"{SVG_NS}\""));
            }
            let mut a = attrs.clone();
            a.push(("s:id".into(), id.to_string()));
            a.sort();
            for (k, v) in &a {
                o.push_str(&format!(" {k}=\"{}\"", scene_escape(v, true)));
            }
            let children = p.kids.get(id).cloned().unwrap_or_default();
            if children.is_empty() && text.is_empty() {
                o.push_str("/>");
            } else {
                o.push('>');
                o.push_str(&scene_escape(text, false));
                for c in &children {
                    w(p, c, false, o);
                }
                o.push_str(&format!("</svg:{tag}>"));
            }
        }
        let mut o = String::new();
        w(self, "scene", true, &mut o);
        o
    }
}

/// Each frame folded, a full frame starting a fresh player (S1-FOLD-SESSION).
fn fold_session(frames: &[String]) -> Vec<String> {
    let mut player = Player::default();
    frames
        .iter()
        .map(|f| {
            if f.contains("full=\"true\"") {
                player = Player::default();
            }
            player.apply(f);
            player.fold()
        })
        .collect()
}

fn lines(text: &str) -> Vec<String> {
    text.lines().filter(|l| !l.is_empty()).map(str::to_string).collect()
}

/// A differing line named, then the files compared whole.
fn assert_lines(what: &str, ours: &[String], golden: &[String]) {
    if let Some(i) = ours.iter().zip(golden).position(|(a, b)| a != b) {
        panic!("{what} differ at line {}:\n  rust {}\n  gold {}", i + 1, ours[i], golden[i]);
    }
    assert_eq!(ours.len(), golden.len(), "{what}: the number of lines");
}

#[test]
fn the_order_files_are_plan_0254s() {
    for (name, sha) in [("golden-order-frames.txt", ORDER_FRAMES_SHA256), ("golden-order-folds.txt", ORDER_FOLDS_SHA256), ("golden-folds.txt", FOLDS_SHA256)] {
        assert_eq!(hex(&weft_xforms::hash::digest("SHA-256", read(name).as_bytes()).unwrap()), sha, "{name}");
    }
}

#[test]
fn rust_producer_frames_are_the_order_frames_byte_for_byte() {
    let script = read("scripts/graph-first.script");
    let trace = weft_xforms::trace::run_script(&read("cl/graph-first.form.xml"), &read("cl/graph-first.ir.xml"), &script);
    let ours: Vec<String> = trace.lines().filter_map(|l| l.strip_prefix("f ")).map(str::to_string).collect();
    let golden = lines(&read("golden-order-frames.txt"));
    assert_eq!(ours.len(), 6, "the script's six frames");
    assert!(ours.iter().filter(|f| f.contains(" before=\"")).count() >= 2, "the producer's frames carry `before'");
    assert_lines("the producer frames", &ours, &golden[..6]);
}

#[test]
fn the_order_frames_fold_to_the_order_folds() {
    assert_lines("the order folds", &fold_session(&lines(&read("golden-order-frames.txt"))), &lines(&read("golden-order-folds.txt")));
}

#[test]
fn the_golden_frames_fold_to_the_golden_folds() {
    assert_lines("the golden folds", &fold_session(&lines(&read("golden-frames.txt"))), &lines(&read("golden-folds.txt")));
}
