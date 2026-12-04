//! cl plan-0715 (decision 1223): `weft xslt -o DIRECTORY' writes what
//! xsl:result-document makes (XSLT 3.0 §25.1 Creating Secondary Results), and
//! nothing outside DIRECTORY unless it is told to. Until cl plan-0715 the
//! command printed the principal result and dropped the others without a word.
//! Run as a user runs it: the built binary, a child process, its own scratch
//! directory.
use std::path::{Path, PathBuf};
use std::process::Command;

/// The built binary: beside this test's directory (target/PROFILE/deps/..),
/// under the crate-name prefix (decision 1109).
fn binary() -> PathBuf {
    let ws = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml")).unwrap();
    let table = ws.find("\n[workspace.metadata.crate-names]").expect("the setting's table");
    let name = ws[table..].lines().find(|l| l.starts_with("prefix")).and_then(|l| l.split('"').nth(1)).expect("prefix = ...").to_string();
    std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// A scratch directory, gone when dropped. Its name has what a URI escapes.
struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!("weft 100%25 {name} {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Scratch(std::fs::canonicalize(d).unwrap())
    }
    /// The stylesheet whose template for / is BODY, run in this directory with
    /// ARGS before it: (exit code, stdout, stderr).
    fn run(&self, args: &[&str], body: &str) -> (i32, String, String) {
        std::fs::write(self.0.join("s.xsl"), format!(r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0"><xsl:output omit-xml-declaration="yes"/><xsl:output name="latin" encoding="iso-8859-1"/><xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#)).unwrap();
        std::fs::write(self.0.join("d.xml"), "<d>\u{e9}</d>").unwrap();
        let o = Command::new(binary()).arg("xslt").args(args).args(["s.xsl", "d.xml"]).current_dir(&self.0).output().expect("the binary runs");
        (o.status.code().unwrap_or(-1), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
    }
    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap_or_else(|e| format!("({name}: {})", e.kind()))
    }
    /// Every file under the directory but the stylesheet and the source.
    fn files(&self) -> Vec<String> {
        fn walk(d: &Path, root: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
                if e.is_dir() && !e.is_symlink() {
                    walk(&e, root, out);
                } else if !e.is_symlink() {
                    out.push(e.strip_prefix(root).unwrap().to_string_lossy().into_owned());
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.0, &self.0, &mut out);
        out.retain(|f| f != "s.xsl" && f != "d.xml");
        out.sort();
        out
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const TWO: &str = r#"<main/><xsl:result-document href="a.xml"><a><xsl:value-of select="d"/></a></xsl:result-document><xsl:result-document href="sub/b%20c.html" method="html"><html><br/></html></xsl:result-document>"#;

#[test]
fn two_secondary_results_are_written_each_by_its_own_parameters() {
    let s = Scratch::new("two");
    assert_eq!(s.run(&["-o", "out"], TWO), (0, "<main/>\n".into(), String::new()));
    assert_eq!(s.files(), ["out/a.xml", "out/sub/b c.html"]);
    assert_eq!(s.read("out/a.xml"), "<a>\u{e9}</a>");
    let html = s.read("out/sub/b c.html");
    assert!(html.contains("<br>") && !html.contains("<br/>"), "the html method: {html}");
}

#[test]
fn an_encoding_is_the_file_s() {
    let s = Scratch::new("encoding");
    let body = r#"<xsl:result-document href="l.xml" format="latin"><a><xsl:value-of select="d"/></a></xsl:result-document><xsl:result-document href="u.xml" encoding="UTF-16"><a/></xsl:result-document>"#;
    // secondary results alone: no principal result is printed
    assert_eq!(s.run(&["-o", "."], body), (0, String::new(), String::new()));
    let l = std::fs::read(s.0.join("l.xml")).unwrap();
    assert!(l.ends_with(b"<a>\xe9</a>"), "{l:?}");
    assert!(std::fs::read(s.0.join("u.xml")).unwrap().starts_with(&[0xfe, 0xff, 0, b'<']));
}

#[test]
fn with_nowhere_to_put_them_the_command_says_so() {
    let s = Scratch::new("nowhere");
    let (code, out, err) = s.run(&[], TWO);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.contains("a.xml, sub/b%20c.html") && err.contains("-o"), "{err}");
    assert_eq!(s.files(), [""; 0]);
    // a stylesheet that makes none needs no -o
    assert_eq!(s.run(&[], r#"<xsl:result-document><p/></xsl:result-document>"#), (0, "<p/>\n".into(), String::new()));
    assert_eq!(s.run(&["--allow-outside"], TWO).0, 2);
    assert_eq!(s.run(&["-o"], TWO).0, 1, "-o s.xsl, and d.xml read as a stylesheet");
    assert_eq!(s.run(&["-x"], TWO).0, 2);
}

/// Each href in turn with a first result that may be written: refused, and
/// the first not written either.
/// An xsl:message's content is in the output state the message is in (XSLT 3.0
/// §25.2: xsl:message is not among the instructions that make it temporary; the
/// W3C suite's result-document-1138): a document made there is written, and what
/// is written to the principal result goes there, not into the message. In a
/// variable it is XTDE1480 still (cl plan-0740).
#[test]
fn a_message_s_content_is_in_the_message_s_output_state() {
    let s = Scratch::new("message");
    let doc = r#"<xsl:result-document href="a.xml" omit-xml-declaration="yes"><a/></xsl:result-document>"#;
    for (args, said) in [(&["-o", "out"][..], "m\n"), (&["--quiet", "-o", "quiet"], "")] {
        assert_eq!(s.run(args, &format!("<h><xsl:message>m{doc}</xsl:message></h>")), (0, "<h/>\n".into(), said.into()));
        assert_eq!(s.read(&format!("{}/a.xml", args[args.len() - 1])), "<a/>");
    }
    assert_eq!(s.run(&[], "<xsl:message>m<xsl:result-document><p/></xsl:result-document></xsl:message>"), (0, "<p/>\n".into(), "m\n".into()));
    let (code, out, err) = s.run(&["-o", "var"], &format!("<xsl:variable name=\"v\">{doc}</xsl:variable><h><xsl:copy-of select=\"$v\"/></h>"));
    assert_eq!((code, out.as_str(), err.starts_with("XTDE1480 "), s.read("var/a.xml").as_str()), (1, "", true, "(var/a.xml: entity not found)"));
    // a message in a variable is in its state: the document's error is the message's
    let said = s.run(&["-o", "both"], &format!("<xsl:variable name=\"v\"><xsl:message>m{doc}</xsl:message></xsl:variable><h><xsl:copy-of select=\"$v\"/></h>"));
    assert_eq!((said, s.read("both/a.xml").as_str()), ((0, "<h/>\n".into(), "xsl:message: XTDE1480 xsl:result-document in temporary output state\n".into()), "(both/a.xml: entity not found)"));
}

#[test]
fn an_href_outside_the_directory_is_refused() {
    let s = Scratch::new("outside");
    let absolute = format!("file://{}/x.xml", s.0.display().to_string().replace('%', "%25").replace(' ', "%20"));
    #[cfg(unix)]
    {
        std::fs::create_dir_all(s.0.join("out")).unwrap();
        std::os::unix::fs::symlink(&s.0, s.0.join("out/link")).unwrap();
        std::os::unix::fs::symlink(s.0.join("x.xml"), s.0.join("out/dangling.xml")).unwrap();
    }
    let mut hrefs = vec!["../x.xml", "sub/../../x.xml", "%2e%2e/x.xml", "%2E%2E%2Fx.xml", "/x-weft-0715.xml", &absolute, "http://example.org/x.xml", "//example.org/x.xml", "sub/", "."];
    if cfg!(unix) {
        hrefs.extend(["link/x.xml", "dangling.xml"]);
    }
    for href in &hrefs {
        let (code, _, err) = s.run(&["-o", "out"], &format!(r#"<xsl:result-document href="first.xml"><f/></xsl:result-document><xsl:result-document href="{href}"><x/></xsl:result-document>"#));
        assert_eq!(code, 1, "{href}");
        assert!(err.starts_with("FOER0000 xsl:result-document: "), "{href}: {err}");
        assert_eq!(s.files(), [""; 0], "{href}");
    }
    // inside it by another way round is inside it
    assert_eq!(s.run(&["-o", "out"], r#"<xsl:result-document href="../out/y.xml"><y/></xsl:result-document>"#).0, 0);
    // and the option that allows it
    assert_eq!(s.run(&["-o", "out", "--allow-outside"], r#"<xsl:result-document href="../x.xml"><x/></xsl:result-document>"#).0, 0);
    assert_eq!(s.files(), ["out/y.xml", "x.xml"]);
}

/// XSLT 3.0 §25.2: `It is a dynamic error for a transformation to generate
/// two or more final result trees with the same URI' (XTDE1490), and `for a
/// stylesheet to write to an external resource and read from the same
/// resource during a single transformation' (XTDE1500).
#[test]
fn one_file_twice_and_a_file_read_are_errors() {
    let s = Scratch::new("clash");
    for (code, hrefs) in [("XTDE1490", ["a.xml", "./a.xml"]), ("XTDE1490", ["a.xml", "%61.xml"]), ("XTDE1500", ["a.xml", "d.xml"]), ("XTDE1500", ["a.xml", "s.xsl"]), ("FOER0000", ["a.xml", "a.xml/b.xml"])] {
        let body: String = hrefs.iter().map(|h| format!(r#"<xsl:result-document href="{h}"><x/></xsl:result-document>"#)).collect();
        let (status, _, err) = s.run(&["-o", "."], &body);
        assert!(status == 1 && err.starts_with(code), "{hrefs:?}: {err}");
        assert_eq!(s.files(), [""; 0], "{hrefs:?}");
    }
    assert_eq!(s.read("d.xml"), "<d>\u{e9}</d>");
}
