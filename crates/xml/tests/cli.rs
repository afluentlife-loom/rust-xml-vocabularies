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
