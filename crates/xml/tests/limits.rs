//! cl plan-0725 (decision 1244): what a stylesheet or query run by `weft' may
//! read, and how long, how deep and with how much it may run. Until then it
//! read whatever its user could and ran until it was killed. Run as a user
//! runs it: the built binary, a child process, its own scratch directory.
use std::io::{Read, Write};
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

type Said = (i32, String, String);

/// What C said; killed (status -1) if it has not ended in a minute, so that a
/// limit that does not hold is a failure here and not a hang.
fn ended(mut c: Child) -> Said {
    fn read(mut from: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut text = String::new();
            from.read_to_string(&mut text).unwrap();
            text
        })
    }
    let (out, err) = (read(c.stdout.take().unwrap()), read(c.stderr.take().unwrap()));
    let start = Instant::now();
    let status = loop {
        match c.try_wait().unwrap() {
            Some(status) => break status.code().unwrap_or(-1),
            None if start.elapsed() > Duration::from_secs(60) => {
                c.kill().unwrap();
                c.wait().unwrap();
                break -1;
            }
            None => std::thread::sleep(Duration::from_millis(2)),
        }
    };
    (status, out.join().unwrap(), err.join().unwrap())
}

/// A scratch directory, gone when dropped: `in', where the stylesheet is and
/// what it may read, and `out', where the secrets are.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Scratch {
    fn new(name: &str) -> Scratch {
        let d = std::env::temp_dir().join(format!("weft-limits-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("in/sub")).unwrap();
        std::fs::create_dir_all(d.join("out")).unwrap();
        let s = Scratch(std::fs::canonicalize(d).unwrap());
        for (f, text) in [
            ("out/s.xml", "<s>SECRET</s>"),
            ("out/s.txt", "SECRET"),
            ("out/s.json", r#"{"s": "SECRET"}"#),
            ("out/m.xqm", r#"module namespace m = "m"; declare variable $m:s := "SECRET";"#),
            ("in/d.xml", "<d><i>1</i></d>"),
            ("in/sub/a.xml", "<a>ALLOWED</a>"),
        ] {
            std::fs::write(s.0.join(f), text).unwrap();
        }
        s.sheet("../out/m.xsl", r#"<xsl:template name="xsl:initial-template"><r>SECRET</r></xsl:template>"#);
        s.sheet("../out/v.xsl", r#"<xsl:variable name="v" select="'SECRET'"/>"#);
        s
    }
    /// The stylesheet in/NAME whose declarations are BODY.
    fn sheet(&self, name: &str, body: &str) {
        std::fs::write(self.0.join("in").join(name), format!(r##"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:f="f" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:map="http://www.w3.org/2005/xpath-functions/map" exclude-result-prefixes="#all" version="3.0"><xsl:output omit-xml-declaration="yes"/>{body}</xsl:stylesheet>"##)).unwrap();
    }
    fn run(&self, args: &[&str]) -> Said {
        ended(Command::new(binary()).args(args).current_dir(&self.0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("the binary runs"))
    }
    /// A stylesheet whose initial template makes CONTENT (DECLARED beside it),
    /// run under FLAGS.
    fn xslt(&self, flags: &[&str], content: &str, declared: &str) -> Said {
        self.sheet("s.xsl", &format!(r#"{declared}<xsl:template name="xsl:initial-template">{content}</xsl:template>"#));
        self.run(&[&["xslt"], flags, &["in/s.xsl"]].concat())
    }
}

fn select(e: &str) -> String {
    format!(r#"<xsl:value-of select="{e}"/>"#)
}

/// SAID is the refusal LEAD begins, and nothing was printed.
#[track_caller]
fn refused(said: Said, lead: &str) {
    assert!(said.0 == 1 && said.1.is_empty() && said.2.starts_with(lead), "{lead}: {said:?}");
}

// ---------------------------------------------------------------------
// reads

/// Each way a stylesheet names a file: (what it makes, its declarations, the
/// code it has where the file is not there).
fn readers(file: &dyn Fn(&str) -> String) -> Vec<(String, String, &'static str)> {
    let f = |n: &str| file(n);
    let by = |e: String, code| (select(&e), String::new(), code);
    vec![
        by(format!("doc('{}')", f("s.xml")), "FODC0002"),
        by(format!("document('{}')", f("s.xml")), "FODC0002"),
        by(format!("unparsed-text('{}')", f("s.txt")), "FOUT1170"),
        by(format!("unparsed-text-lines('{}')", f("s.txt")), "FOUT1170"),
        by(format!("json-doc('{}')?s", f("s.json")), "FOUT1170"),
        by(format!("transform(map{{'stylesheet-location': '{}', 'initial-template': xs:QName('xsl:initial-template')}})?output", f("m.xsl")), "FOXT0002"),
        by(format!("load-xquery-module('m', map{{'location-hints': '{}'}})?variables?*", f("m.xqm")), "FOQM0002"),
        (format!(r#"<xsl:source-document href="{}">{}</xsl:source-document>"#, f("s.xml"), select(".")), String::new(), "FODC0002"),
        (format!(r#"<xsl:source-document href="{}" streamable="yes">{}</xsl:source-document>"#, f("s.xml"), select(".")), String::new(), "FODC0002"),
        (select("$v"), format!(r#"<xsl:include href="{}"/>"#, f("v.xsl")), "XTSE0165"),
        (select("$v"), format!(r#"<xsl:import href="{}"/>"#, f("v.xsl")), "XTSE0165"),
    ]
}

#[test]
fn every_way_to_name_a_file_is_refused_at_the_code_of_one_not_there() {
    let s = Scratch::new("reads");
    for (content, declared, code) in readers(&|f| format!("../out/{f}")) {
        // with no flag it is read, as it was
        let (status, out, _) = s.xslt(&[], &content, &declared);
        assert!(status == 0 && out.contains("SECRET"), "{content} {declared}: {out}");
        for flags in [&["--no-read"][..], &["--read", "in"], &["--untrusted"]] {
            let said = s.xslt(flags, &content, &declared);
            assert!(!said.2.contains("SECRET") && said.2.contains("not read, outside what may be: "), "{said:?}");
            refused(said, code);
        }
        // and where --read allows it, it is read
        let (status, out, _) = s.xslt(&["--read", "in", "--read", "out"], &content, &declared);
        assert!(status == 0 && out.contains("SECRET"), "{content} {declared}: {out}");
    }
    // the same code and the same words for a file that is not there
    let said = |f: &str| s.xslt(&["--no-read"], &format!("<xsl:try>{}<xsl:catch>{}</xsl:catch></xsl:try>", select(&format!("doc('../out/{f}')")), select("$err:code, $err:description")), "").1.replace(f, "F");
    assert_eq!(said("s.xml"), said("no.xml"));
}

#[test]
fn no_spelling_of_a_place_outside_is_inside() {
    let s = Scratch::new("spelling");
    let root = s.0.display().to_string();
    let mut uris = vec![
        "sub/../../out/s.xml".to_string(),
        "%2e%2e/out/s.xml".into(),
        "..%2Fout%2Fs.xml".into(),
        format!("file://{root}/out/s.xml"),
        format!("file://{root}/in/../out/s.xml"),
        format!("{root}/out/s.xml"),
    ];
    // a directory whose name only begins as the one allowed does
    std::fs::create_dir_all(s.0.join("inside")).unwrap();
    std::fs::write(s.0.join("inside/s.xml"), "<s>SECRET</s>").unwrap();
    uris.push("../inside/s.xml".into());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(s.0.join("out"), s.0.join("in/link")).unwrap();
        std::os::unix::fs::symlink(s.0.join("out/s.xml"), s.0.join("in/link.xml")).unwrap();
        uris.extend(["link/s.xml".into(), "link.xml".into()]);
    }
    for u in &uris {
        refused(s.xslt(&["--read", "in"], &select(&format!("doc('{u}')")), ""), "FODC0002 ");
    }
    // inside by another way round is inside
    assert_eq!(s.xslt(&["--read", "in"], &select("doc('../out/../in/sub/a.xml')"), "").1, "ALLOWED\n");
}

/// What is under a --read directory and no regular file is not read: a FIFO
/// was waited for, for ever.
#[cfg(unix)]
#[test]
fn a_fifo_is_not_waited_for() {
    let s = Scratch::new("fifo");
    assert!(Command::new("mkfifo").arg(s.0.join("in/fifo")).status().unwrap().success());
    // (the clock only so that a failure is one)
    refused(s.xslt(&["--read", "in", "--timeout", "20"], "", r#"<xsl:import href="fifo"/>"#), "XTSE0165 ");
}

#[test]
fn what_the_command_line_names_is_read() {
    let s = Scratch::new("named");
    s.sheet("s.xsl", &format!(r#"<xsl:template match="/">{}</xsl:template>"#, select("count(document('')/*), count(doc('d.xml')//i), doc-available('sub/a.xml')")));
    for flags in [&["--no-read"][..], &["--untrusted"]] {
        assert_eq!(s.run(&[&["xslt"], flags, &["in/s.xsl", "in/d.xml"]].concat()), (0, "1 1 false\n".into(), String::new()));
    }
    // a limit stands anywhere among the arguments
    assert_eq!(s.run(&["xslt", "in/s.xsl", "--read", "in/sub", "in/d.xml"]).1, "1 1 true\n");
    assert_eq!(s.run(&["xslt", "--untrusted", "in/s.xsl", "in/d.xml", "--read", "in/sub"]).1, "1 1 true\n");
}

#[test]
fn xpath_and_xquery_read_by_the_same_rule() {
    let s = Scratch::new("languages");
    let doc = "string(doc('out/s.xml'))";
    let module = "import module namespace m = 'm' at 'out/m.xqm'; $m:s";
    std::fs::write(s.0.join("in/q.xq"), "string(doc('../out/s.xml'))").unwrap();
    for (args, code) in [(&["xpath", doc][..], "FODC0002 "), (&["xquery", "-e", doc], "FODC0002 "), (&["xquery", "-e", module], "XQST0059 "), (&["xquery", "in/q.xq"], "FODC0002 ")] {
        assert_eq!(s.run(args).1, "SECRET\n");
        assert_eq!(s.run(&[args, &["--read", "out"]].concat()).1, "SECRET\n");
        refused(s.run(&[args, &["--no-read"]].concat()), code);
        refused(s.run(&[args, &["--untrusted"]].concat()), code);
    }
    assert_eq!(s.run(&["xpath", "--untrusted", "string(//i)", "in/d.xml"]).1, "1\n");
}

// ---------------------------------------------------------------------
// time

/// Loops no limit of the evaluator's ends: the inner one asks the outer's
/// item, or it would be computed once.
const LOOP: &str = "count((1 to 1000000)[let $a := . return count((1 to 1000000)[. mod 7 = $a + 8]) = 1])";

/// SAID's refusal is the clock's, and it took about 0.3 seconds.
#[track_caller]
fn timed_out(run: impl FnOnce() -> Said) {
    let t = Instant::now();
    refused(run(), "XPDY0130 quota-deadline: the time limit of 0.3 s has passed\n");
    let took = t.elapsed();
    assert!(took >= Duration::from_millis(300) && took < Duration::from_secs(5), "{took:?}");
}

#[test]
fn the_clock_ends_a_run_whatever_it_is_doing() {
    let s = Scratch::new("time");
    let clock = &["--timeout", "0.3"][..];
    timed_out(|| s.run(&["xpath", "--timeout", "0.3", LOOP]));
    timed_out(|| s.run(&["xquery", "--timeout", "0.3", "-e", LOOP]));
    timed_out(|| s.xslt(clock, &select(LOOP), ""));
    // under an xsl:try
    timed_out(|| s.xslt(clock, &format!("<xsl:try>{}<xsl:catch>CAUGHT</xsl:catch></xsl:try>", select(LOOP)), ""));
    // while it is compiled
    timed_out(|| s.xslt(clock, "x", &format!(r#"<xsl:variable name="z" static="yes" select="{LOOP}"/>"#)));
    // building a tree and evaluating nothing, in a transformation it runs
    s.sheet("t.xsl", r#"<xsl:template name="xsl:initial-template"><xsl:for-each select="1 to 1000000"><xsl:for-each select="1 to 1000000"><xsl:if test=". lt 0"/></xsl:for-each></xsl:for-each></xsl:template>"#);
    timed_out(|| s.xslt(&["--timeout", "0.3", "--read", "in"], r#"<xsl:sequence select="transform(map{'stylesheet-location': 't.xsl'})?output"/>"#, ""));
}

#[test]
fn the_clock_ends_a_wait() {
    // for an input nobody writes
    timed_out(|| {
        let mut c = Command::new(binary());
        let mut c = c.args(["xpath", "--timeout", "0.3", "1", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let _held = c.stdin.take();
        ended(c)
    });
}

/// A result made in time is written, however slowly it is read.
#[test]
fn the_clock_does_not_cut_a_result_already_made() {
    let mut c = Command::new(binary()).args(["xpath", "--timeout", "2", "string-join((1 to 200000) ! 'abcdefgh')"]).stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(2500));
    let mut text = String::new();
    c.stdout.take().unwrap().read_to_string(&mut text).unwrap();
    assert_eq!((text.len(), c.wait().unwrap().code()), (1_600_001, Some(0)));
}

/// The clock and the memory's cap keep a stylesheet that streams streaming: a
/// limit of the evaluator's own has the source read whole first.
#[test]
fn a_timed_or_capped_run_streams() {
    let s = Scratch::new("streams");
    for flag in [["--timeout", "60"], ["--max-memory", "16"]] {
        streams(&s, flag);
    }
}

fn streams(s: &Scratch, [flag, value]: [&str; 2]) {
    s.sheet("s.xsl", r#"<xsl:mode streamable="yes" on-no-match="shallow-copy"/>"#);
    let mut c = Command::new(binary()).args(["xslt", flag, value, "--no-read", "in/s.xsl", "-"]).current_dir(&s.0).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (mut input, mut output) = (c.stdin.take().unwrap(), c.stdout.take().unwrap());
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let writer = std::thread::spawn(move || {
        write!(input, "<r>{}", "<i>1</i>".repeat(40_000)).unwrap();
        input.flush().unwrap();
        // the input's end only once output has been read (or will not be)
        let read = wait.recv_timeout(Duration::from_secs(30)).is_ok();
        write!(input, "</r>").unwrap();
        read
    });
    let mut first = vec![0; 100_000];
    output.read_exact(&mut first).unwrap();
    let _ = go.send(());
    output.read_to_end(&mut first).unwrap();
    assert!(writer.join().unwrap(), "no part before the input's end");
    assert!(c.wait().unwrap().success());
}

// ---------------------------------------------------------------------
// steps, depth, memory

const DOWN: &str = r#"<xsl:function name="f:down"><xsl:param name="n"/><xsl:sequence select="if ($n eq 0) then 0 else f:down($n - 1) + 1"/></xsl:function>"#;

/// (Two hundred thousand items where a constant is counted: one of fewer steps
/// than 100,000 is worked out as it is planned, and costs none.)
#[test]
fn steps_are_counted_wherever_they_are_taken() {
    let s = Scratch::new("steps");
    let few = &["--max-steps", "200", "--read", "in"][..];
    let spent = "XPDY0130 quota-steps: ";
    assert_eq!(s.xslt(&["--max-steps", "100000"], &select("f:down(60)"), DOWN).1, "60\n");
    refused(s.xslt(few, &select("f:down(60)"), DOWN), spent);
    refused(s.run(&["xpath", "--max-steps", "200", "count((1 to 200000)[. mod 7 = 1])"]), spent);
    refused(s.run(&["xquery", "--max-steps", "200", "-e", "declare function local:d($n) { if ($n eq 0) then 0 else local:d($n - 1) + 1 }; local:d(60)"]), spent);
    // a loop that builds and evaluates nothing
    refused(s.xslt(few, r#"<xsl:for-each select="1 to 1000"><a/></xsl:for-each>"#, ""), spent);
    // in a transformation the stylesheet runs, which had a budget of its own:
    // once, and fifty times, each inside it
    s.sheet("t.xsl", &format!(r#"{DOWN}<xsl:param name="n"/><xsl:template name="xsl:initial-template">{}</xsl:template>"#, select("f:down($n)")));
    let inner = |n: &str| format!("string(transform(map{{'stylesheet-location': 't.xsl', 'stylesheet-params': map{{QName('', 'n'): {n}}}}})?output)");
    assert_eq!(s.xslt(few, &select(&inner("3")), "").1, "3\n");
    refused(s.xslt(few, &select(&inner("60")), ""), spent);
    refused(s.xslt(few, &select(&format!("for $i in 1 to 50 return {}", inner("3"))), ""), spent);
    // and as they are taken there, not once it has ended
    s.sheet("t.xsl", r#"<xsl:template name="xsl:initial-template"><xsl:for-each select="1 to 1000000"><xsl:for-each select="1 to 1000000"><xsl:if test=". lt 0"/></xsl:for-each></xsl:for-each></xsl:template>"#);
    refused(s.xslt(few, r#"<xsl:sequence select="transform(map{'stylesheet-location': 't.xsl'})?output"/>"#, ""), spent);
    // while a stylesheet is compiled
    refused(s.xslt(few, "x", r#"<xsl:variable name="z" static="yes" select="count((1 to 200000)[. mod 7 = 1])"/>"#), spent);
    // and no xsl:try or try/catch outlives it, whatever the catch does
    for catch in ["<xsl:catch>CAUGHT</xsl:catch>", "<xsl:catch/>"] {
        refused(s.xslt(few, &format!("<xsl:try>{}{catch}</xsl:try>", select("f:down(60)")), DOWN), spent);
    }
    refused(s.run(&["xquery", "--max-steps", "200", "-e", "try { count((1 to 200000)[. mod 7 = 1]) } catch * { () }"]), spent);
}

#[test]
fn depth_is_counted_through_a_transformation_it_runs() {
    let s = Scratch::new("depth");
    let deep = "XPDY0130 recursion-depth: ";
    for (n, flags) in [(40, &["--max-depth", "50"][..]), (60, &["--max-depth", "100"])] {
        assert_eq!(s.xslt(flags, &select(&format!("f:down({n})")), DOWN).1, format!("{n}\n"));
    }
    refused(s.xslt(&["--max-depth", "50"], &select("f:down(60)"), DOWN), deep);
    refused(s.run(&["xquery", "--max-depth", "50", "-e", "declare function local:d($n) { local:d($n + 1) + 1 }; local:d(1)"]), deep);
    refused(s.xslt(&["--max-depth", "50"], r#"<xsl:call-template name="xsl:initial-template"/>"#, ""), deep);
    // each transformation is one call deep or two; until cl plan-0725 each
    // began again from none
    let itself = r#"<xsl:param name="n" select="30"/><xsl:template name="xsl:initial-template"><r><xsl:sequence select="if ($n eq 0) then () else transform(map{'stylesheet-location': static-base-uri(), 'stylesheet-params': map{QName('', 'n'): $n - 1}})?output"/></r></xsl:template>"#;
    s.sheet("s.xsl", itself);
    assert_eq!(s.run(&["xslt", "--max-depth", "100", "in/s.xsl"]).0, 0);
    refused(s.run(&["xslt", "--max-depth", "20", "in/s.xsl"]), deep);
}

#[test]
fn memory_held_past_its_limit_ends_the_run() {
    let s = Scratch::new("memory");
    let (small, over) = (&["--max-memory", "16"][..], "XPDY0130 quota-memory: ");
    let double = r#"<xsl:function name="f:d"><xsl:param name="s"/><xsl:param name="n"/><xsl:sequence select="if ($n eq 0) then $s else f:d($s || $s, $n - 1)"/></xsl:function>"#;
    let grown = |n: u32| select(&format!("string-length(f:d('abcdefgh', {n}))"));
    assert_eq!(s.xslt(small, &grown(10), double).1, "8192\n");
    refused(s.xslt(small, &grown(24), double), over);
    refused(s.run(&["xpath", "--max-memory", "16", "count((1 to 1000000) ! string(.))"]), over);
    refused(s.run(&["xquery", "--max-memory", "16", "-e", "count(for $i in 1 to 1000000 return <a/>)"]), over);
    // a tree built by a loop that evaluates nothing
    refused(s.xslt(small, r#"<xsl:for-each select="1 to 300000"><a><b/></a></xsl:for-each>"#, ""), over);
    // while a stylesheet is compiled
    refused(s.xslt(small, "x", r#"<xsl:variable name="z" static="yes" select="count((1 to 1000000) ! string(.))"/>"#), over);
}

/// What C said, and the most memory it had resident, MiB: the peak the kernel
/// keeps, read every millisecond as it runs.
#[cfg(target_os = "linux")]
fn ended_at_peak(c: Child) -> (Said, u64) {
    let status = format!("/proc/{}/status", c.id());
    let reads = std::thread::spawn(move || {
        let mut peak = 0;
        // (gone, or a zombie with no memory, once it has ended)
        while let Some(kb) = std::fs::read_to_string(&status).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("VmHWM:")?.trim().strip_suffix(" kB")?.parse::<u64>().ok())) {
            peak = peak.max(kb >> 10);
            std::thread::sleep(Duration::from_millis(1));
        }
        peak
    });
    (ended(c), reads.join().unwrap())
}

/// cl plan-0737 (decision 1262): the limit is the process's, whatever is
/// allocating. Until then it was a count the evaluator read, and an input or a
/// module without an end was read to the memory there was.
#[cfg(target_os = "linux")]
#[test]
fn memory_is_a_cap() {
    let s = Scratch::new("cap");
    s.sheet("tree.xsl", r#"<xsl:template name="xsl:initial-template"><xsl:for-each select="1 to 100000"><xsl:for-each select="1 to 100000"><a><b/></a></xsl:for-each></xsl:for-each></xsl:template>"#);
    s.sheet("join.xsl", r#"<xsl:template name="xsl:initial-template"><xsl:value-of select="string-length(string-join((1 to 100000) ! string-join((1 to 100000) ! 'abcdefgh')))"/></xsl:template>"#);
    s.sheet("zero.xsl", r#"<xsl:import href="/dev/zero"/>"#);
    for cap in [64, 512] {
        let mib = cap.to_string();
        // the cap of --untrusted is 512, and its own
        let flags = if cap == 512 { vec!["--untrusted", "--timeout", "60"] } else { vec!["--max-memory", &mib] };
        let mut cases = vec![vec!["xslt", "in/tree.xsl"], vec!["xpath", "1", "-"], vec!["xslt", "in/tree.xsl", "-"]];
        // up to its last bytes: the thread that says so is not held to it
        cases.push(vec!["xquery", "-e", "count(for $i in 1 to 100000, $j in 1 to 100000 return <a/>)"]);
        if cap == 64 {
            cases.push(vec!["xslt", "in/zero.xsl"]);
            // large blocks freed, which malloc would keep
            cases.push(vec!["xslt", "in/join.xsl"]);
        } else {
            // small ones, which take more of the heap than they ask for
            cases.push(vec!["xquery", "-e", "count((1 to 20000) ! array{ (1 to 2000) ! string(.) })"]);
        }
        for args in cases {
            let mut c = Command::new(binary()).args(&args).args(&flags).current_dir(&s.0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            let mut input = c.stdin.take().unwrap();
            let feeds = std::thread::spawn(move || while input.write_all(&[b'<'; 65536]).is_ok() {});
            let (said, peak) = ended_at_peak(c);
            feeds.join().unwrap();
            assert!(said.2.ends_with(&format!(" held, over the limit of {cap} MiB ({} bytes)\n", cap << 20)) && said.2.lines().count() == 1, "{said:?}");
            refused(said, "XPDY0130 quota-memory: ");
            // the program itself is about 15 MiB of it (a debug build's 30)
            let more = if cfg!(debug_assertions) { 45 } else { 30 };
            assert!(peak < cap + more, "{args:?} under {cap} MiB held {peak}");
        }
    }
}

/// A run that stays under the cap is the run without it.
#[test]
fn under_its_cap_a_run_is_the_same() {
    let s = Scratch::new("under");
    let made = r#"<r><xsl:for-each select="1 to 5000"><a n="{.}"><xsl:value-of select="f:down(3), string-join((1 to .) ! 'x')"/></a></xsl:for-each></r>"#;
    let free = s.xslt(&[], made, DOWN);
    assert!(free.0 == 0 && free.1.len() > 10_000_000, "{}", free.1.len());
    assert_eq!(s.xslt(&["--max-memory", "256"], made, DOWN), free);
    // an error is the same one
    assert_eq!(s.xslt(&["--max-memory", "256"], &select("1 div 0"), ""), s.xslt(&[], &select("1 div 0"), ""));
}

// ---------------------------------------------------------------------
// the whole of it, and its misuse

#[test]
fn untrusted_sets_every_limit_and_a_flag_overrides_its_own() {
    let s = Scratch::new("untrusted");
    let nothing = r#"<xsl:for-each select="1 to 1000000"><xsl:for-each select="1 to 1000000"><a/></xsl:for-each></xsl:for-each>"#;
    refused(s.xslt(&["--untrusted", "--max-steps", "200"], nothing, ""), "XPDY0130 quota-steps: ");
    // (a debug build's frames fill the stack before 10,000 calls)
    let deep = if cfg!(debug_assertions) { "XPDY0130 recursion-stack: " } else { "XPDY0130 recursion-depth: a declared function of arity 1 not applied: 10000 calls deep" };
    refused(s.xslt(&["--untrusted"], &select("f:down(12000)"), DOWN), deep);
    refused(s.xslt(&["--untrusted"], &select("string-length(string-join((1 to 1000000) ! 'abcdefgh') => replace('a', string-join((1 to 1000) ! 'x')))"), ""), "XPDY0130 quota-memory: ");
    timed_out(|| s.xslt(&["--timeout", "0.3", "--untrusted"], &select(LOOP), ""));
    // its own clock: ten seconds of a wait, where nothing else can end the run
    let mut c = Command::new(binary()).args(["xpath", "--untrusted", "1", "-"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let held = c.stdin.take();
    std::thread::sleep(Duration::from_secs(9));
    assert!(c.try_wait().unwrap().is_none(), "ended before ten seconds");
    std::thread::sleep(Duration::from_secs(3));
    let ended = c.try_wait().unwrap().and_then(|s| s.code());
    let _ = c.kill();
    drop(held);
    assert_eq!(ended, Some(1));
    // its own steps: a release build takes them in a few seconds
    if !cfg!(debug_assertions) {
        refused(s.xslt(&["--untrusted", "--timeout", "120"], &nothing.replace("<a/>", r#"<xsl:if test=". lt 0"/>"#), ""), "XPDY0130 quota-steps: the step budget of 100000000 ");
    }
    // each limit is said by --help, as it is
    let help = s.run(&["--help"]).1;
    for l in ["--timeout 10", "--max-steps 100000000", "--max-depth 10000", "--max-memory 512"] {
        assert!(help.contains(l), "{l}: {help}");
    }
}

#[test]
fn untrusted_writes_where_o_says_and_no_further() {
    let s = Scratch::new("writes");
    let one = |href: &str| format!(r#"<xsl:result-document href="{href}"><x/></xsl:result-document>"#);
    assert_eq!(s.xslt(&["--untrusted", "-o", "made"], &one("x.xml"), "").0, 0);
    assert_eq!(std::fs::read_to_string(s.0.join("made/x.xml")).unwrap(), "<x/>");
    refused(s.xslt(&["--untrusted", "-o", "made"], &one("../y.xml"), ""), "FOER0000 xsl:result-document: ");
    refused(s.xslt(&["--untrusted"], &one("x.xml"), ""), "FOER0000 xsl:result-document made x.xml with nowhere");
    assert_eq!(s.xslt(&["--untrusted", "-o", "made", "--allow-outside"], &one("../y.xml"), "").0, 2);
    assert!(!s.0.join("y.xml").exists());
}

#[test]
fn a_limit_misused_is_a_usage_error_and_nothing_runs() {
    let s = Scratch::new("usage");
    for flags in [
        &["--timeout"][..],
        &["--timeout", "0"],
        &["--timeout", "-1"],
        &["--timeout", "soon"],
        &["--timeout", "inf"],
        &["--timeout", "1", "--timeout", "2"],
        &["--max-steps", "0"],
        &["--max-steps", "1.5"],
        &["--max-depth", "x"],
        &["--max-memory", "0"],
        &["--max-memory", "99999999999999999"],
        &["--no-read", "--read", "in"],
        &["--read", ""],
        &["--read", "nowhere"],
        &["--read", "in/d.xml"],
    ] {
        let (status, out, err) = s.run(&[&["xpath", "1"], flags].concat());
        assert!(status == 2 && out.is_empty() && !err.is_empty(), "{flags:?}: {status} {out} {err}");
    }
    // a misspelt flag is no flag: it is never passed over
    for a in [&["xslt", "--no-raed", "in/s.xsl"][..], &["xquery", "--no-raed", "-e", "1"], &["xpath", "--no-raed", "1", "in/d.xml"]] {
        assert_eq!(s.run(a).0, 2, "{a:?}");
    }
    // the query's text is never read as one
    assert_eq!(s.run(&["xquery", "-e", "--untrusted"]).0, 1);
}
