//! The chunk-fed reader held to the whole parse over files (cl plan-0699):
//!
//!     chunks SIZES DIRECTORY...     each .xml, .xsl, .xslt, .xsd, .xhtml and
//!         .ent file below, read whole and in chunks of each of SIZES
//!         (`1,7,65536'): the trees equal, or both refused
//!     chunks --events FILE SIZE     FILE's events counted and nothing kept,
//!         read in chunks of SIZE: for its peak memory
//!     chunks --tree FILE            the same of the whole parse
//!
//! External entities are read from the file system.

use std::path::Path;
use std::rc::Rc;
use weft_xdm::reader::{parse_chunks, Events, Feed, Start};
use weft_xdm::{dtd, Document, NodeRef, XdmResult};

/// A tree as text, everything the reading gives a node.
fn dump(n: NodeRef<'_>, out: &mut String) {
    use std::fmt::Write;
    for n in std::iter::once(n).chain(n.descendants()) {
        let _ = writeln!(out, "{:?} {:?} {:?} {:?} {:?}", n.kind(), n.name(), n.value(), n.entity_base(), n.parent().map(|p| p.document_order()));
        for (p, u) in n.namespace_declarations() {
            let _ = writeln!(out, " xmlns:{p}={u}");
        }
        for a in n.attributes() {
            let _ = writeln!(out, " {:?} {:?} {:?} {}", a.name(), a.value(), a.attr_type(), a.document_order());
        }
    }
}

fn text(doc: &XdmResult<Rc<Document>>) -> String {
    match doc {
        Ok(d) => {
            let mut s = String::new();
            dump(d.root_ref(), &mut s);
            s
        }
        Err(_) => "refused".to_string(),
    }
}

fn files(d: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(d) else { return };
    let mut all: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    all.sort();
    for p in all {
        if p.is_dir() {
            files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["xml", "xsl", "xslt", "xsd", "xhtml", "ent"].contains(&e)) {
            out.push(p);
        }
    }
}

/// The bytes as the hosts decode them: the byte order mark's encoding, the
/// declaration's ISO-8859-1, else UTF-8.
fn decode(b: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&b[..b.len().min(200)]).to_ascii_lowercase();
    let utf16 = |b: &[u8], of: fn([u8; 2]) -> u16| (b.len() % 2 == 0).then(|| String::from_utf16(&b.chunks(2).map(|c| of([c[0], c[1]])).collect::<Vec<_>>()).ok()).flatten();
    match b {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        _ if ["iso-8859-1", "latin1"].iter().any(|e| head.contains(&format!("encoding=\"{e}\"")) || head.contains(&format!("encoding='{e}'"))) => Some(b.iter().map(|b| *b as char).collect()),
        _ => String::from_utf8(b.to_vec()).ok(),
    }
}

#[derive(Default)]
struct Count(u64, u64);

impl Events for Count {
    fn start(&mut self, _: Start<'_>) -> XdmResult<()> {
        self.0 += 1;
        Ok(())
    }
    fn end(&mut self) -> XdmResult<()> {
        Ok(())
    }
    fn text(&mut self, t: &str) -> XdmResult<()> {
        self.1 += t.len() as u64;
        Ok(())
    }
    fn comment(&mut self, _: &str, _: Option<Rc<str>>) -> XdmResult<()> {
        Ok(())
    }
    fn pi(&mut self, _: &str, _: &str, _: Option<Rc<str>>) -> XdmResult<()> {
        Ok(())
    }
}

/// The most resident memory this process has held (Linux), in KiB.
fn peak() -> String {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).map(|l| l.split_whitespace().nth(1).unwrap_or("?").to_string())).unwrap_or("?".into())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let started = std::time::Instant::now();
    match args.as_slice() {
        [w, file, size] if w == "--events" => {
            let mut feed = Feed::new(Count::default(), Some(file));
            let mut input = std::fs::File::open(file).expect("the file");
            let mut buf = vec![0; size.parse().expect("a size")];
            loop {
                let n = std::io::Read::read(&mut input, &mut buf).expect("read");
                if n == 0 {
                    break;
                }
                feed.push(&buf[..n]).expect("well-formed");
            }
            let c = feed.finish().expect("well-formed");
            println!("events: {} elements, {} bytes of text, {:.2} s, peak {} KiB", c.0, c.1, started.elapsed().as_secs_f64(), peak());
        }
        [w, file] if w == "--tree" => {
            let d = Document::parse(&std::fs::read_to_string(file).expect("the file")).expect("well-formed");
            println!("tree: {} nodes, {:.2} s, peak {} KiB", d.node_count(), started.elapsed().as_secs_f64(), peak());
        }
        [sizes, dirs @ ..] if !dirs.is_empty() => {
            let sizes: Vec<usize> = sizes.split(',').map(|s| s.parse().expect("a size")).collect();
            let mut all = Vec::new();
            dirs.iter().for_each(|d| files(Path::new(d), &mut all));
            let (mut equal, mut refused, mut differ) = (0, 0, 0);
            for f in &all {
                let bytes = std::fs::read(f).expect("the file");
                let base = f.display().to_string();
                dtd::with_file_system(|| {
                    let whole = match decode(&bytes) {
                        Some(t) => text(&Document::parse_at(&t, &base)),
                        None => "refused".into(),
                    };
                    let bad: Vec<String> = sizes.iter().filter_map(|s| {
                        let r = parse_chunks(bytes.chunks(*s), Some(&base));
                        (text(&r) != whole).then(|| format!("in chunks of {s}: {}", r.err().map_or("another tree".to_string(), |e| e.message)))
                    }).collect();
                    if !bad.is_empty() {
                        differ += 1;
                        println!("DIFFERS {base}: whole {}, {}", if whole == "refused" { "refused" } else { "a tree" }, bad.join("; "));
                    } else if whole == "refused" {
                        refused += 1;
                    } else {
                        equal += 1;
                    }
                });
            }
            println!("{} files at chunks of {sizes:?}: {equal} the same tree, {refused} refused by both, {differ} differ", all.len());
            std::process::exit((differ > 0) as i32);
        }
        _ => {
            eprintln!("usage: chunks SIZES DIRECTORY... | --events FILE SIZE | --tree FILE");
            std::process::exit(2);
        }
    }
}
