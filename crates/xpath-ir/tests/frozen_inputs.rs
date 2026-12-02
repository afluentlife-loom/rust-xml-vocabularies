//! The frozen inputs (plan-0043 S5): every file this port carries that the
//! CL engine exports or that this port derives itself — the exports, the
//! generated crates, and the supplements the CL export does not carry
//! (tools/emit-*.py's tables, qt3-universe-modules.json, the parity
//! sample) — is listed in docs/frozen-inputs.tsv with its SHA-256 and the
//! source digest it was made at (a corpus, an engine revision, a source
//! table's sha256). David, 2026-10-29: the ports "can now be independent
//! … to the extent that these are frozen and any change should trigger a
//! more general enquiry". So a change FAILS here, naming the file and the
//! digests; regenerating a file and updating its row is a deliberate act,
//! made in the same commit as the enquiry it answers, never silently.
//! An `external' row (plan-0055 S3) pins an input a run reads from a
//! variable and this repository does not carry: checked when set, skipped
//! with its reason when not.
//! A row whose digest reads `manifest:PATH' (plan-0064 S4, plan-0049 P1)
//! takes its SHA-256 and size from the vendored export-manifest.json — the
//! one `manifest' row, itself pinned by digest — at PATH, the file's path
//! in the CL export; the export moves by copying its files and its manifest
//! in one commit, and a file that is not the manifest's bytes FAILS.

use std::path::{Path, PathBuf};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// FIPS 180-4 SHA-256 (no external crate in this workspace).
fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
        0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
        0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
        0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    let mut w = [0u32; 64];
    for block in msg.chunks_exact(64) {
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[test]
fn sha256_known_answers() {
    assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(
        sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

/// The source digest a file states in its head — the forms the exports and
/// the emitters write — for the failure message. A grammar's
/// "engine-revision" and the manifest's engine "short" first: the manifest
/// also names each case file's corpus, which is not its own source
/// (plan-0081 S1).
fn stated_digest(head: &str) -> String {
    for (open, close) in [("\"engine-revision\":\"", "\""), ("\"short\":\"", "\""), ("\"corpus\":\"", "\""),("engine revision : ", "\n"), ("at engine ", ")"), ("(sha256 ", ")"), ("sha256 of the files read ", ")"), ("sha256 of the blocks ", ")")] {
        if let Some(i) = head.find(open) {
            let rest = &head[i + open.len()..];
            return rest[..rest.find(close).unwrap_or(rest.len()).min(64)].trim().to_string();
        }
    }
    "none".to_string()
}

/// The head a source digest is looked for in: the first 64 KB (the
/// headers are in the first lines; ucatable.rs's runs long).
fn head_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[..bytes.len().min(65536)]).into_owned()
}

/// A directory's digest: the SHA-256 of the manifest `sha256sum' writes for
/// its regular files, each `HEX  ./REL' on a line, sorted bytewise by path —
/// `cd DIR && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum
/// | sha256sum' — and the files' total size.
fn directory_digest(dir: &Path) -> std::io::Result<(String, u64)> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let name = e.file_name().to_string_lossy().into_owned();
            let t = e.file_type()?;
            if t.is_dir() {
                walk(&e.path(), &format!("{rel}/{name}"), out)?;
            } else if t.is_file() {
                out.push((format!("{rel}/{name}"), e.path()));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(dir, ".", &mut files)?;
    files.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let (mut manifest, mut bytes) = (String::new(), 0u64);
    for (rel, path) in files {
        let data = std::fs::read(path)?;
        bytes += data.len() as u64;
        manifest.push_str(&format!("{}  {rel}\n", sha256(&data)));
    }
    Ok((sha256(manifest.as_bytes()), bytes))
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a fixture written to disk: a page has no file system to write it in (cl plan-0559, tools/green.sh js)")]
fn directory_digest_known_answer() {
    // the shell's answer for this tree (the command in directory_digest's doc)
    // the test target's temp directory, and the process id where there is one
    // (WASI preview 1 has neither; cl plan-0234)
    let pid = if cfg!(target_os = "wasi") { 0 } else { std::process::id() };
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("frozen-inputs-dir-{pid}"));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("a"), "x\n").unwrap();
    std::fs::write(dir.join("sub/b"), "").unwrap();
    std::fs::write(dir.join("B"), "B").unwrap();
    let got = directory_digest(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(got.unwrap(), ("48237851c464147b15bfa9cddbe840d50690927339a48cc7f997125202b32b74".to_string(), 3));
}

/// An EXTERNAL row (plan-0055 S3, plan-0049 R-R2): an input a run reads that
/// this repository does not carry, named by the variable the run takes it
/// from (`$QT3_XQUERY_CASES'). Absent, it is skipped with the row's reason;
/// present, it must be the bytes frozen — a file's SHA-256, or a
/// directory's (directory_digest) — or the row FAILS like any other. The
/// engine revision that produced it is recorded in the row; neither input
/// states one, so it is not checked.
fn check_external(path: &str, digest: &str, bytes: &str, made_by: &str, failures: &mut Vec<String>, skipped: &mut Vec<String>) {
    let var = path.strip_prefix('$').unwrap_or_else(|| panic!("docs/frozen-inputs.tsv: an external row names its input by a $VARIABLE, not {path}"));
    let Ok(at) = std::env::var(var) else {
        skipped.push(format!("{path} is not set, so it is not checked ({made_by})"));
        return;
    };
    let at = Path::new(&at);
    let now = if at.is_dir() { directory_digest(at) } else { std::fs::read(at).map(|d| (sha256(&d), d.len() as u64)) };
    match now {
        Err(e) => failures.push(format!("{path} = {}: frozen at sha256 {digest}, now unreadable ({e})", at.display())),
        Ok((now, n)) if now != digest => failures.push(format!(
            "{path} = {}: CONTENT CHANGED — frozen at sha256 {digest} ({bytes} bytes), now sha256 {now} ({n} bytes)",
            at.display()
        )),
        Ok(_) => {}
    }
}

/// The vendored CL export manifest (cl tools/export-manifest.lisp, written
/// by EXPORT-ALL): its engine revision and dirty flag, and each file's
/// (SHA-256, bytes) by its path in the export.
struct ExportManifest {
    revision: String,
    dirty: bool,
    files: std::collections::BTreeMap<String, (String, String)>,
}

fn read_export_manifest(text: &str) -> Result<ExportManifest, String> {
    use weft_xpath_ir::json::{self, Json};
    let doc = json::parse(text).map_err(|e| format!("not JSON: {e:?}"))?;
    if doc.get("format").and_then(Json::as_str) != Some("cl-export-manifest") {
        return Err("its format is not cl-export-manifest".into());
    }
    let engine = doc.get("engine").ok_or("no engine")?;
    let revision = engine.get("short").and_then(Json::as_str).ok_or("no engine short revision")?.to_string();
    let dirty = engine.get("dirty") != Some(&Json::Bool(false));
    let mut files = std::collections::BTreeMap::new();
    for f in doc.get("files").and_then(Json::as_arr).ok_or("no files")? {
        let path = f.get("path").and_then(Json::as_str).ok_or("a file without its path")?;
        let sha = f.get("sha256").and_then(Json::as_str).ok_or_else(|| format!("{path} without its sha256"))?;
        let Some(Json::Num(bytes)) = f.get("bytes") else { return Err(format!("{path} without its bytes")) };
        if files.insert(path.to_string(), (sha.to_string(), bytes.clone())).is_some() {
            return Err(format!("{path} listed twice"));
        }
    }
    Ok(ExportManifest { revision, dirty, files })
}

/// The rows of docs/frozen-inputs.tsv, `manifest:PATH' digests resolved
/// against the one `manifest' row's file; FAILURES names a row that cannot
/// be resolved.
fn resolved_rows(tsv: &str, root: &Path, failures: &mut Vec<String>) -> Vec<[String; 7]> {
    let rows: Vec<[String; 7]> = tsv
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|line| {
            let cols: Vec<&str> = line.split('\t').collect();
            let [path, digest, bytes, kind, source_digest, source, made_by, ..] = cols[..] else {
                panic!("docs/frozen-inputs.tsv: a row without its seven columns: {line}");
            };
            [path, digest, bytes, kind, source_digest, source, made_by].map(str::to_string)
        })
        .collect();
    let manifests: Vec<&[String; 7]> = rows.iter().filter(|r| r[3] == "manifest").collect();
    let manifest = match manifests[..] {
        [] => None,
        [m] => match std::fs::read_to_string(root.join(&m[0])).map_err(|e| e.to_string()).and_then(|t| read_export_manifest(&t)) {
            Ok(x) => Some((m[0].clone(), x)),
            Err(e) => {
                failures.push(format!("{}: the export manifest does not read ({e})", m[0]));
                None
            }
        },
        _ => panic!("docs/frozen-inputs.tsv: {} `manifest' rows; a re-pin vendors ONE export's manifest", manifests.len()),
    };
    if let Some((at, m)) = &manifest {
        if m.dirty {
            failures.push(format!("{at}: the export at {} was made from a DIRTY tree (\"dirty\" is not false); pin a clean export", m.revision));
        }
    }
    rows.into_iter()
        .filter_map(|mut r| {
            let Some(export_path) = r[1].strip_prefix("manifest:").map(str::to_string) else { return Some(r) };
            match &manifest {
                None => failures.push(format!("{}: its digest is {}, and no `manifest' row vendors a manifest", r[0], r[1])),
                Some((at, m)) => match m.files.get(&export_path) {
                    None => failures.push(format!("{}: its digest is {}, which {at} (cl {}) does not list", r[0], r[1], m.revision)),
                    Some((sha, bytes)) => {
                        r[1] = sha.clone();
                        r[2] = bytes.clone();
                        return Some(r);
                    }
                },
            }
            None
        })
        .collect()
}

#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a directory listed: a page has no file system to list (cl plan-0559, tools/green.sh js)")]
fn frozen_inputs_unchanged() {
    let root = workspace_root();
    let manifest = std::fs::read_to_string(root.join("docs/frozen-inputs.tsv")).expect("docs/frozen-inputs.tsv");
    let mut failures = Vec::new();
    let mut skipped = Vec::new();
    let mut rows = 0;
    for row in resolved_rows(&manifest, &root, &mut failures) {
        let [path, digest, bytes, kind, source_digest, source, made_by] = row.each_ref().map(String::as_str);
        rows += 1;
        if kind == "external" {
            check_external(path, digest, bytes, made_by, &mut failures, &mut skipped);
            continue;
        }
        let data = match std::fs::read(root.join(path)) {
            Ok(d) => d,
            Err(e) => {
                failures.push(format!("{path}: frozen at sha256 {digest}, now unreadable ({e})"));
                continue;
            }
        };
        let now = sha256(&data);
        if now != digest {
            failures.push(format!(
                "{path}: CONTENT CHANGED — frozen at sha256 {digest} ({bytes} bytes), now sha256 {now} ({} bytes)",
                data.len()
            ));
        }
        // The source digest: stated by the file itself, or (for a
        // supplement derived from another file) by its source.
        if source_digest != "-" {
            let (where_, head) = if source == "-" {
                (path.to_string(), head_of(&data))
            } else {
                (source.to_string(), std::fs::read(root.join(source)).map(|d| head_of(&d)).unwrap_or_default())
            };
            if !head.contains(source_digest) {
                failures.push(format!(
                    "{path}: SOURCE DIGEST CHANGED — made at {source_digest}, {} now states {}",
                    if source == "-" { "the file".to_string() } else { format!("its source {where_}") },
                    stated_digest(&head)
                ));
            }
        }
    }
    for s in &skipped {
        eprintln!("SKIPPED (external): {s}");
    }
    assert!(rows > 0, "docs/frozen-inputs.tsv lists nothing");
    assert!(
        failures.is_empty(),
        "\n{} of {rows} frozen inputs moved (docs/frozen-inputs.tsv; plan-0043 S5). A frozen input changing is an \
         enquiry, not a regeneration: find out why it moved, and if the change is wanted, update its row in the same \
         commit as the record that says so.\n  {}\n",
        failures.len(),
        failures.iter().map(|f| format!("FROZEN: {f}")).collect::<Vec<_>>().join("\n  ")
    );
}

/// Every file of the generated crate has its row (plan-0099 S1): a table
/// the export adds is carried only with the row that freezes it. The
/// export at 9ab8fc91 added function_signatures_40.rs, and the check
/// above, which reads the rows it is given, would have let it in unrowed.
#[test]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "a directory listed: a page has no file system to list (cl plan-0559, tools/green.sh js)")]
fn every_generated_table_is_frozen() {
    let root = workspace_root();
    let tsv = std::fs::read_to_string(root.join("docs/frozen-inputs.tsv")).expect("docs/frozen-inputs.tsv is readable");
    let rowed: std::collections::BTreeSet<&str> = tsv.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split('\t').next()).collect();
    let dir = "crates/xdm-generated/src";
    let mut unrowed: Vec<String> = std::fs::read_dir(root.join(dir))
        .expect("the generated crate's sources")
        .map(|e| format!("{dir}/{}", e.expect("an entry").file_name().to_string_lossy()))
        .filter(|p| !rowed.contains(p.as_str()))
        .collect();
    unrowed.sort();
    assert!(unrowed.is_empty(), "generated files without a row in docs/frozen-inputs.tsv: {unrowed:?}");
}
