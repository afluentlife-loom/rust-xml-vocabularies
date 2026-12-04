//! cl plan-0737 (decision 1263): what xsl:message says, on standard error as it
//! is raised. Until then `weft' evaluated it and wrote nothing. Run as a user
//! runs it: the built binary, a child process, its own scratch directory.
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The built binary: beside this test's directory (target/PROFILE/deps/..),
/// under the crate-name prefix (decision 1109).
fn binary() -> PathBuf {
    let ws = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml")).unwrap();
    let table = ws.find("\n[workspace.metadata.crate-names]").expect("the setting's table");
    let name = ws[table..].lines().find(|l| l.starts_with("prefix")).and_then(|l| l.split('"').nth(1)).expect("prefix = ...").to_string();
    std::env::current_exe().unwrap().parent().unwrap().parent().unwrap().join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// A scratch directory, gone when dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Scratch {
    fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!("weft-messages-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Scratch(d)
    }
    /// s.xsl, its declarations BODY.
    fn sheet(&self, body: &str) {
        std::fs::write(self.0.join("s.xsl"), format!(r##"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:f="f" xmlns:err="http://www.w3.org/2005/xqt-errors" xmlns:map="http://www.w3.org/2005/xpath-functions/map" exclude-result-prefixes="#all" version="3.0"><xsl:output omit-xml-declaration="yes"/>{body}</xsl:stylesheet>"##)).unwrap();
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(binary());
        c.args(args).current_dir(&self.0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        c
    }
    /// The status, standard output and standard error of ARGS run.
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let o = self.command(args).output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
    }
}

fn initial(content: &str) -> String {
    format!(r#"<xsl:template name="xsl:initial-template">{content}</xsl:template>"#)
}

/// C's status, or None where it has not ended in ten seconds (it is killed).
fn status(c: &mut Child) -> Option<i32> {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        if let Some(s) = c.try_wait().unwrap() {
            return s.code();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = c.kill();
    let _ = c.wait();
    None
}

/// (what the initial template makes, the status, the result, what its messages
/// say, the error): with --quiet all but the messages are the same.
const CELLS: &[(&str, i32, &str, &str, &str)] = &[
    ("<xsl:message>one</xsl:message><r/><xsl:message>two</xsl:message>", 0, "<r/>\n", "one\ntwo\n", ""),
    (r#"<r/><xsl:message select="1 to 3, 'x'"/>"#, 0, "<r/>\n", "1 2 3 x\n", ""),
    // both, the select first (XSLT 3.0 §23.1)
    (r#"<r/><xsl:message select="'first '">second</xsl:message>"#, 0, "<r/>\n", "first second\n", ""),
    (r#"<r/><xsl:message>see <b a="1">x</b></xsl:message>"#, 0, "<r/>\n", "see <b a=\"1\">x</b>\n", ""),
    ("<r/><xsl:message/>", 0, "<r/>\n", "\n", ""),
    (r#"<r><xsl:for-each select="1 to 3"><xsl:message select="."/></xsl:for-each></r>"#, 0, "<r/>\n", "1\n2\n3\n", ""),
    // ended, once it has been said: XTMM9000, or the error-code's
    (r#"<r/><xsl:message terminate="yes">why</xsl:message><xsl:message>never</xsl:message>"#, 1, "", "why\n", "XTMM9000 xsl:message terminate=\"yes\"\n"),
    (r#"<r/><xsl:message terminate="{'yes'}" error-code="f:MINE">why</xsl:message>"#, 1, "", "why\n", "MINE xsl:message terminate=\"yes\"\n"),
    (r#"<xsl:try><xsl:message terminate="yes">why</xsl:message><xsl:catch><c><xsl:value-of select="$err:code"/></c></xsl:catch></xsl:try>"#, 0, "<c>err:XTMM9000</c>\n", "why\n", ""),
    (r#"<xsl:assert test="1 = 2">why</xsl:assert><r/>"#, 1, "", "why\n", "XTMM9001 xsl:assert\n"),
    (r#"<xsl:assert test="1 = 1">why</xsl:assert><r/>"#, 0, "<r/>\n", "", ""),
    // what cannot be a message is said in its place, and is not the run's error
    (r#"<xsl:message><xsl:attribute name="a">1</xsl:attribute></xsl:message><r/>"#, 0, "<r/>\n", "xsl:message: XTDE0420 an attribute `a` in the content of a document node (XSLT 3.0 §5.7.1)\n", ""),
    (r#"<xsl:message select="'x'"><xsl:sequence select="1 div 0"/></xsl:message><r/>"#, 0, "<r/>\n", "xsl:message: FOAR0001 division by zero\n", ""),
    (r#"<xsl:assert test="1 = 2" select="1 div 0"/><r/>"#, 1, "", "xsl:message: FOAR0001 division by zero\n", "XTMM9001 xsl:assert\n"),
    // nor is an error its content raises: it is said, and the run goes on (XSLT
    // 3.0 §23.1; cl plan-0740; the W3C suite's message-0404, -0408 and -0409)
    (r#"<r><xsl:message><m><xsl:value-of select="100 div 0"/></m></xsl:message></r>"#, 0, "<r/>\n", "xsl:message: FOAR0001 division by zero\n", ""),
    (r#"<r><xsl:message select="map{1: true(), 0: false()}"/></r>"#, 0, "<r/>\n", "xsl:message: XTDE0450 a map cannot be added to the content of a node\n", ""),
    (r#"<r><xsl:message select="function($x){$x*2}"/></r>"#, 0, "<r/>\n", "xsl:message: XTDE0450 a function item cannot be added to the content of a node\n", ""),
    (r#"<a/><xsl:message select="error(QName('f', 'f:MINE'), 'mine')"/><b/><xsl:message>after</xsl:message>"#, 0, "<a/><b/>\n", "xsl:message: MINE mine\nafter\n", ""),
    (r#"<r><xsl:for-each select="1, 0, 2"><xsl:message select="4 idiv ."/><i/></xsl:for-each></r>"#, 0, "<r><i/><i/><i/></r>\n", "4\nxsl:message: FOAR0001 division by zero\n2\n", ""),
    // what was made of it before the error is not said, and what it bound is gone
    (r#"<xsl:message>half <xsl:variable name="a" select="1"/><xsl:value-of select="$a idiv 0"/></xsl:message><xsl:variable name="b" select="'B'"/><r><xsl:value-of select="$b"/></r>"#, 0, "<r>B</r>\n", "xsl:message: FOAR0001 division by zero\n", ""),
    // an xsl:try around it has nothing to catch
    (r#"<xsl:try><r/><xsl:message select="1 div 0"/><xsl:catch><c/></xsl:catch></xsl:try>"#, 0, "<r/>\n", "xsl:message: FOAR0001 division by zero\n", ""),
    // terminate="yes" ends the run still, with the message's code and not its content's
    (r#"<r/><xsl:message terminate="yes" select="1 div 0"/>"#, 1, "", "xsl:message: FOAR0001 division by zero\n", "XTMM9000 xsl:message terminate=\"yes\"\n"),
    (r#"<r/><xsl:message terminate="yes" error-code="f:MINE" select="1 div 0"/>"#, 1, "", "xsl:message: FOAR0001 division by zero\n", "MINE xsl:message terminate=\"yes\"\n"),
    (r#"<xsl:try><xsl:message terminate="yes" select="1 div 0"/><xsl:catch errors="err:XTMM9000"><c/></xsl:catch></xsl:try>"#, 0, "<c/>\n", "xsl:message: FOAR0001 division by zero\n", ""),
    // one that terminates inside another's content is an error in that content
    (r#"<xsl:message>out <xsl:message terminate="yes">in</xsl:message></xsl:message><r/>"#, 0, "<r/>\n", "in\nxsl:message: XTMM9000 xsl:message terminate=\"yes\"\n", ""),
    // its attributes are not its content
    (r#"<xsl:message terminate="{1 idiv 0}">m</xsl:message><r/>"#, 1, "", "m\n", "FOAR0001 division by zero\n"),
    // what this port refuses by name is no error of the content's
    (r#"<xsl:message select="transform(map{'package-name': 'p'})"/><r/>"#, 1, "", "", "NOTYET xslt: fn:transform's packages\n"),
    // said, though what it was said in is taken back
    (r#"<xsl:try><a/><xsl:message>tried</xsl:message><xsl:sequence select="error()"/><xsl:catch><r/></xsl:catch></xsl:try>"#, 0, "<r/>\n", "tried\n", ""),
    // what fn:transform runs says too
    (r#"<xsl:sequence select="transform(map{'stylesheet-text': '&lt;xsl:stylesheet version=&quot;3.0&quot; xmlns:xsl=&quot;http://www.w3.org/1999/XSL/Transform&quot;>&lt;xsl:template name=&quot;xsl:initial-template&quot;>&lt;xsl:message>inner&lt;/xsl:message>&lt;r/>&lt;/xsl:template>&lt;/xsl:stylesheet>'})?output"/>"#, 0, "<r/>\n", "inner\n", ""),
    // and an error after them comes after them
    (r#"<xsl:message>before</xsl:message><xsl:sequence select="1 div 0"/>"#, 1, "", "before\n", "FOAR0001 division by zero\n"),
];

#[test]
fn each_message_is_written_and_quiet_writes_none() {
    let s = Scratch::new("cells");
    for (content, status, result, messages, error) in CELLS {
        s.sheet(&initial(content));
        assert_eq!(s.run(&["xslt", "s.xsl"]), (*status, result.to_string(), format!("{messages}{error}")), "{content}");
        assert_eq!(s.run(&["xslt", "s.xsl", "--quiet"]), (*status, result.to_string(), error.to_string()), "{content}");
    }
}

/// An xsl:break or xsl:next-iteration in a message is in no xsl:iterate's tail
/// (XSLT 3.0 §7.2, XTSE3120).
#[test]
fn a_message_is_no_tail_of_an_iteration() {
    let s = Scratch::new("tail");
    for i in ["break", "next-iteration"] {
        s.sheet(&initial(&format!("<r><xsl:iterate select=\"1 to 3\"><i/><xsl:message><xsl:{i}/></xsl:message></xsl:iterate></r>")));
        let (status, out, err) = s.run(&["xslt", "s.xsl"]);
        assert_eq!((status, out.as_str()), (1, ""));
        assert!(err.starts_with(&format!("XTSE3120 xsl:{i} is not in the tail of an xsl:iterate")), "{err}");
    }
}

/// A limit reached in a message's content is still the run's: it is the host's,
/// and no error of the content's (cl plan-0740), whether messages are written or
/// not, and in a content beside a select.
#[test]
fn a_limit_in_a_message_ends_the_run() {
    let s = Scratch::new("limit");
    s.sheet(&format!(r#"{}<xsl:function name="f:f"><xsl:param name="n"/><xsl:sequence select="1 + f:f($n + 1)"/></xsl:function>"#, initial(r#"<xsl:message select="f:f(1)"/><r/>"#)));
    for flags in [&["--max-depth", "50"][..], &["--max-depth", "50", "--quiet"]] {
        let said = s.run(&[&["xslt", "s.xsl"], flags].concat());
        assert!(said.0 == 1 && said.1.is_empty() && said.2.starts_with("XPDY0130 recursion-depth: "), "{said:?}");
    }
    s.sheet(&initial(r#"<xsl:message select="'x'"><xsl:for-each select="1 to 1000000"><xsl:value-of select=". + 1"/></xsl:for-each></xsl:message><r/>"#));
    for flags in [&["--max-steps", "5000"][..], &["--max-steps", "5000", "--quiet"]] {
        assert_eq!(s.run(&[&["xslt", "s.xsl"], flags].concat()), (1, String::new(), "XPDY0130 quota-steps: the step budget of 5000 is spent\n".to_string()), "{flags:?}");
    }
}

#[test]
fn a_message_is_written_as_it_is_raised() {
    let s = Scratch::new("raised");
    // it waits for an input that comes only once the message has been read
    s.sheet(r#"<xsl:mode streamable="yes"/><xsl:template match="/"><r><xsl:apply-templates select="d/i"/></r></xsl:template><xsl:template match="i"><xsl:message select="string(.)"/></xsl:template>"#);
    let mut c = s.command(&["xslt", "s.xsl", "-"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut input = c.stdin.take().unwrap();
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let writer = std::thread::spawn(move || {
        write!(input, "<d>{}", "<i>a</i>".repeat(40_000)).unwrap();
        input.flush().unwrap();
        let read = wait.recv_timeout(Duration::from_secs(30)).is_ok();
        write!(input, "<i>z</i></d>").unwrap();
        read
    });
    let mut err = BufReader::new(c.stderr.take().unwrap());
    let mut first = String::new();
    err.read_line(&mut first).unwrap();
    let _ = go.send(());
    let mut rest = String::new();
    err.read_to_string(&mut rest).unwrap();
    assert!(writer.join().unwrap(), "no message before the input's end");
    assert_eq!((first.as_str(), rest.len(), rest.ends_with("a\nz\n")), ("a\n", 80_000, true));
    assert_eq!(status(&mut c), Some(0));
}

/// Nobody reads them, and the run is still ended by its clock.
#[test]
fn messages_nobody_reads_do_not_hold_the_clock() {
    let s = Scratch::new("unread");
    s.sheet(&initial(r#"<xsl:for-each select="1 to 1000000"><xsl:message select="."/></xsl:for-each>"#));
    let t = Instant::now();
    let mut c = s.command(&["xslt", "--timeout", "0.3", "s.xsl"]).spawn().unwrap();
    assert_eq!(status(&mut c), Some(1));
    assert!(t.elapsed() >= Duration::from_millis(300) && t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}

/// Where they cannot be written at all, the run is what it is without them.
#[test]
fn a_closed_standard_error_fails_nothing() {
    let s = Scratch::new("closed");
    s.sheet(&initial(r#"<r><xsl:for-each select="1 to 1000"><xsl:message select="."/></xsl:for-each></r>"#));
    let mut c = s.command(&["xslt", "s.xsl"]).spawn().unwrap();
    drop(c.stderr.take());
    let mut out = String::new();
    c.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    assert_eq!((status(&mut c), out.as_str()), (Some(0), "<r/>\n"));
}

#[test]
fn quiet_is_xslt_s() {
    let s = Scratch::new("usage");
    assert_eq!(s.run(&["xquery", "--quiet", "-e", "1"]).0, 2);
    assert!(s.run(&["--help"]).1.contains("--quiet"));
}
