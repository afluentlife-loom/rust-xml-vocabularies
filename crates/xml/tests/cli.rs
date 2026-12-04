//! The command's cells (cl plan-0655): each of its three languages over a
//! file and over standard input, its errors and its usage, run as a user
//! runs it — the built binary, a child process.
use std::io::Write;
use std::process::{Command, Stdio};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The workspace's crate-name prefix, the binary's name (decision 1109).
fn bin_name() -> String {
    let ws = std::fs::read_to_string(root().join("Cargo.toml")).unwrap();
    let table = ws.find("\n[workspace.metadata.crate-names]").expect("the setting's table");
    ws[table..].lines().find(|l| l.starts_with("prefix")).and_then(|l| l.split('"').nth(1)).expect("prefix = ...").to_string()
}

/// The built binary: beside this test's directory (target/PROFILE/deps/..).
fn binary() -> std::path::PathBuf {
    std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join(format!("{}{}", bin_name(), std::env::consts::EXE_SUFFIX))
}

/// The binary run with ARGS (and STDIN): (exit code, stdout, stderr).
fn run(args: &[&str], stdin: Option<&str>) -> (i32, String, String) {
    let mut c = Command::new(binary())
        .args(args)
        .current_dir(root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    if let Some(text) = stdin {
        c.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    }
    drop(c.stdin.take());
    let o = c.wait_with_output().unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
}

#[test]
fn xpath_with_no_context_and_over_a_file() {
    assert_eq!(run(&["xpath", "(1 to 3) ! (. * 2)"], None), (0, "2 4 6\n".into(), String::new()));
    assert_eq!(run(&["xpath", "count(//book)", "corpus/catalog.xml"], None).1, "3\n");
}

#[test]
fn xquery_text_file_and_stdin() {
    assert_eq!(run(&["xquery", "-e", "for $x in (1, 2) return <a n='{$x}'/>"], None).1, "<a n=\"1\"/><a n=\"2\"/>\n");
    assert_eq!(run(&["xquery", "-e", "sum(//i)", "-"], Some("<r><i>1</i><i>2</i></r>")).1, "3\n");
    let dir = std::env::temp_dir().join(format!("weft-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let q = dir.join("q.xq");
    std::fs::write(&q, "declare variable $n := 2; string-join((1 to $n) ! string(), ',')").unwrap();
    assert_eq!(run(&["xquery", q.to_str().unwrap()], None).1, "1,2\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn xslt_over_the_catalog_is_the_compiled_catalog_s_answer() {
    // the bytes crates/stylesheets/catalog's runner prints for the same
    // source (the AOT crate, itself held to the CL engine's answer by
    // tools/stylesheet-differential.sh)
    let (code, out, err) = run(&["xslt", "corpus/catalog.xsl", "corpus/catalog.xml"], None);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out, "<report owner=\"Afluent Life\" items=\"4\"><entry pos=\"1\" of=\"3\" id=\"b1\" authors=\"2\">Requisite Variety [W. R. Ashby, S. Beer]</entry><entry pos=\"2\" of=\"3\" id=\"b2\" authors=\"1\">Attention &amp; Control [pb]<recent/></entry><free id=\"b3\">Cybernetics</free><others><other kind=\"magazine\" title=\"Loom Quarterly\"/></others><total>41.5</total></report>\n");
}

#[test]
fn errors_are_codes_and_usage_exits_two() {
    let (code, out, err) = run(&["xpath", "1 +"], None);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.starts_with("XPST0003 "), "{err}");
    let (code, _, err) = run(&["xpath", "error(xs:QName('err:FOER0000'), 'no')"], None);
    assert_eq!(code, 1);
    assert!(err.starts_with("FOER0000 "), "{err}");
    let (code, _, err) = run(&["xpath", "doc('no-such-file.xml')"], None);
    assert_eq!(code, 1);
    assert!(err.starts_with("FODC0002 "), "{err}");
    assert_eq!(run(&["frobnicate"], None).0, 2);
    let (code, out, _) = run(&["--version"], None);
    assert_eq!(code, 0);
    assert_eq!(out, format!("{} {} ({})\n", bin_name(), env!("CARGO_PKG_VERSION"), env!("CARGO_PKG_NAME")));
}

#[test]
fn a_streamed_source_is_answered_before_it_has_ended() {
    // cl plan-0699: what is read of standard input so far is written, the
    // rest not yet given
    use std::io::Read;
    let dir = std::env::temp_dir().join(format!("weft-stream-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let s = dir.join("s.xsl");
    std::fs::write(&s, "<xsl:stylesheet version='3.0' xmlns:xsl='http://www.w3.org/1999/XSL/Transform'><xsl:mode streamable='yes' on-no-match='shallow-copy'/><xsl:template match='i'><j><xsl:value-of select='.'/></j></xsl:template></xsl:stylesheet>").unwrap();
    let mut c = Command::new(binary()).args(["xslt", s.to_str().unwrap(), "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut input = c.stdin.take().unwrap();
    let mut output = c.stdout.take().unwrap();
    // the input's end is written only once output has been read
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let writer = std::thread::spawn(move || {
        write!(input, "<r>{}", "<i>1</i>".repeat(40_000)).unwrap();
        input.flush().unwrap();
        wait.recv().unwrap();
        write!(input, "<i>2</i></r>").unwrap();
    });
    let mut first = vec![0; 100_000];
    output.read_exact(&mut first).expect("a part, before the input's end");
    go.send(()).unwrap();
    let mut rest = String::new();
    output.read_to_string(&mut rest).unwrap();
    writer.join().unwrap();
    assert!(c.wait().unwrap().success());
    let all = String::from_utf8(first).unwrap() + &rest;
    assert_eq!(all, format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><r>{}<j>2</j></r>\n", "<j>1</j>".repeat(40_000)));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// cl plan-0727 (decision 1247): a conformance notice is a line on stderr
/// with a fixed beginning, and nothing else of the command changes;
/// --no-notices drops it, --strict-conformance is an error in its place.
#[test]
fn xslt_conformance_notices_on_stderr() {
    let dir = std::env::temp_dir().join(format!("weft-notices-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, body: &str| {
        let p = dir.join(name);
        std::fs::write(&p, format!(r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0"><xsl:output method="text"/><xsl:template name="xsl:initial-template">{body}</xsl:template></xsl:stylesheet>"#)).unwrap();
        p.to_str().unwrap().to_string()
    };
    let met = file("met.xsl", r#"<xsl:variable name="d"><a/></xsl:variable><xsl:value-of select="exists(base-uri($d/a/namespace::*[1]))"/><xsl:value-of select="()" _xpath-default-namespace="{''}"/>"#);
    let clean = file("clean.xsl", r#"<xsl:number value="3"/>"#);
    let (code, out, err) = run(&["xslt", &met], None);
    assert_eq!((code, out.as_str()), (0, "true\n"));
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 2, "{err}");
    let begins = |l: &str, cause: &str, spec: &str| l.starts_with(&format!("{}: conformance notice {cause} ({spec}) at file://", bin_name())) && l.contains("met.xsl#/xsl:stylesheet/");
    assert!(begins(lines[0], "shadow-standard-attribute", "XSLT 3.0 \u{a7}3.13.2"), "{}", lines[0]);
    assert!(begins(lines[1], "namespace-node-base-uri", "F&O 3.1 \u{a7}2.5"), "{}", lines[1]);
    assert_eq!(run(&["xslt", "--no-notices", &met], None), (0, "true\n".into(), String::new()));
    // strict: no result, the code of its own namespace, exit 1
    let (code, out, err) = run(&["xslt", "--strict-conformance", &met], None);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.starts_with("Q{urn:cl-xml-vocabularies:conformance}NONCONFORMING conformance notice shadow-standard-attribute "), "{err}");
    // … where only the run meets it, too
    let at_run = file("run.xsl", r#"<xsl:variable name="d"><a/></xsl:variable><xsl:value-of select="exists(base-uri($d/a/namespace::*[1]))"/>"#);
    let (code, out, err) = run(&["xslt", "--strict-conformance", &at_run], None);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("namespace-node-base-uri"), "{err}");
    for args in [&["xslt", clean.as_str()][..], &["xslt", "--strict-conformance", &clean], &["xslt", "--no-notices", &clean]] {
        assert_eq!(run(args, None), (0, "3\n".into(), String::new()), "{args:?}");
    }
    // the specification's own errors are raised with any of them (decision
    // 1255): there is no lenient mode
    let odd = file("odd.xsl", r#"<xsl:value-of select="3" odd=""/>"#);
    for args in [&["xslt", odd.as_str()][..], &["xslt", "--strict-conformance", &odd], &["xslt", "--no-notices", &odd]] {
        let (code, out, err) = run(args, None);
        assert_eq!((code, out.as_str()), (1, ""), "{args:?}");
        assert!(err.starts_with("XTSE0090 the attribute odd on xsl:value-of (XSLT 3.0 \u{a7}3.2), at file://") && err.trim_end().ends_with("odd.xsl#/xsl:stylesheet/xsl:template[1]/xsl:value-of[1]"), "{err}");
    }
    // one or the other
    assert_eq!(run(&["xslt", "--no-notices", "--strict-conformance", &clean], None).0, 2);
    std::fs::remove_dir_all(&dir).unwrap();
}
