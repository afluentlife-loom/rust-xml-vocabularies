//! The port's command (cl plan-0655; decisions 1105 and 1109): an XPath 3.1
//! expression, an XQuery 3.1 main module or an XSLT 3.0 stylesheet run over
//! XML files with the port's libraries, the result serialized to standard
//! output.
//!
//!     weft xpath EXPRESSION [FILE.xml]
//!     weft xquery QUERY.xq [FILE.xml]        (or -e 'QUERY TEXT')
//!     weft xslt [-o DIRECTORY [--allow-outside]] [--quiet] [--no-notices | --strict-conformance] STYLESHEET.xsl [SOURCE.xml]
//!
//! Each takes the limits of [`Limits`] (cl plan-0725): what may be read, and
//! for how long, how deep and with how much; none is set unless asked.
//!
//! FILE.xml (or SOURCE.xml) is the context item / the source document; `-'
//! reads it from standard input. fn:doc and friends read files relative to
//! the query's, the stylesheet's or the current directory. A static or
//! dynamic error is written to standard error as its W3C code and message,
//! and the command exits 1; a usage error exits 2.
//!
//! What xsl:result-document makes is written under -o's DIRECTORY (cl
//! plan-0715; until then it was dropped without a word); with no -o a
//! stylesheet that makes one is an error, so nothing is lost unsaid and
//! nothing is written where the user did not say.
//!
//! What xsl:message says is written to standard error as it is raised (cl
//! plan-0737; until then it was dropped), unless --quiet.
//!
//! Nothing here is new evaluation: XPath is xpath-parse's reader planned and
//! evaluated by xpath-ir (as crates/xpath-ffi compiles an expression),
//! XQuery is xpath-ir's [`xpath_ir::xquery::run_main_module_limited`], and XSLT is
//! xpath-ir's run-time XSLT compiler (its `xslt' feature, route A).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use xdm::arena::TreeArena;
use xdm::rt::Item;
use xdm::{Document, XdmError};
use xpath_ir::ctx::{DocSource, Dyn, Quota};
use xpath_ir::xslt::{Messages, Resources};

/// The usage text, under the binary's name.
fn usage() -> String {
    let b = env!("CARGO_BIN_NAME");
    format!("usage:\n  {b} xpath EXPRESSION [FILE.xml]\n  {b} xquery QUERY.xq [FILE.xml]      {b} xquery -e 'QUERY TEXT' [FILE.xml]\n  {b} xslt [-o DIRECTORY [--allow-outside]] [--quiet]\n       [--no-notices | --strict-conformance] STYLESHEET.xsl [SOURCE.xml]\nFILE.xml or SOURCE.xml `-' reads standard input. XPath and XQuery results are\nserialized with the XML method, no XML declaration (XQuery 3.1 Appendix C.1),\nan XSLT result by its xsl:output. -o: where xsl:result-document's documents go,\neach at its href under DIRECTORY; one that would be outside it is refused unless\n--allow-outside. An xsl:message is written to stderr as it is raised, unless\n--quiet. A conformance notice, a line on stderr, says that a result\ndepends on something known to be evaluated wrongly here: --no-notices drops\nthem, --strict-conformance makes one an error. Errors: the W3C code and message\non stderr, exit 1; a usage error exits 2.\n\
limits, for any of the three; a limit reached is an error (XPDY0130):\n\
\x20 --timeout SECONDS    the run, reading and compiling included\n\
\x20 --read DIRECTORY     read no file but those named here and those under DIRECTORY\n\
\x20                      (repeatable); another is as if it were not there\n\
\x20 --no-read            read no file but those named here\n\
\x20 --max-steps N        expressions evaluated, calls made and items looped over\n\
\x20 --max-depth N        calls of templates and functions inside one another\n\
\x20 --max-memory MIB     memory allocated and not freed, whatever for; not the stacks\n\
\x20 --untrusted          --no-read (or the --read given), --timeout {}, --max-steps {},\n\
\x20                      --max-depth {}, --max-memory {}, each unless given", UNTRUSTED.timeout, UNTRUSTED.steps, UNTRUSTED.depth, UNTRUSTED.memory)
}

/// What --untrusted sets where no flag of its own does: seconds, steps,
/// calls and MiB.
struct Untrusted {
    timeout: u64,
    steps: u64,
    depth: usize,
    memory: u64,
}
const UNTRUSTED: Untrusted = Untrusted { timeout: 10, steps: 100_000_000, depth: 10_000, memory: 512 };

/// The limits on one run (cl plan-0725, decision 1244), the library's own but
/// the clock and the memory: each None, no limit, the default.
#[derive(Default)]
struct Limits {
    timeout: Option<Duration>,
    /// The only directories to read under; the files named as arguments are
    /// read besides.
    read: Option<Vec<String>>,
    steps: Option<u64>,
    depth: Option<usize>,
    /// MiB the process may have allocated and not freed.
    memory: Option<u64>,
}

impl Limits {
    /// ARGS, a subcommand's, less the limits among them, wherever they stand;
    /// None for a limit misused. The text after -e and the directory after -o
    /// are not read as flags.
    fn from<'a>(args: &[&'a str]) -> Option<(Limits, Vec<&'a str>)> {
        fn once<T>(slot: &mut Option<T>, value: Option<T>) -> Option<()> {
            slot.replace(value?).is_none().then_some(())
        }
        fn above_0<T: std::str::FromStr + PartialOrd + Default>(a: Option<&&str>) -> Option<T> {
            a?.parse().ok().filter(|n| *n > T::default())
        }
        let (mut l, mut others, mut none, mut untrusted) = (Limits::default(), Vec::new(), false, false);
        let mut rest = args.iter();
        while let Some(a) = rest.next() {
            match *a {
                "--timeout" => once(&mut l.timeout, above_0(rest.next()).and_then(|s| Duration::try_from_secs_f64(s).ok()))?,
                "--read" => l.read.get_or_insert_default().push(rest.next().filter(|d| !d.is_empty())?.to_string()),
                "--no-read" => none = true,
                "--max-steps" => once(&mut l.steps, above_0(rest.next()))?,
                "--max-depth" => once(&mut l.depth, above_0(rest.next()))?,
                "--max-memory" => once(&mut l.memory, above_0(rest.next()).filter(|m| *m <= u64::MAX >> 20))?,
                "--untrusted" => untrusted = true,
                "-e" | "-o" => others.extend(std::iter::once(*a).chain(rest.next().copied())),
                a => others.push(a),
            }
        }
        if none && l.read.is_some() || untrusted && others.contains(&"--allow-outside") {
            return None;
        }
        if none || untrusted {
            l.read.get_or_insert_default();
        }
        if untrusted {
            l.timeout.get_or_insert(Duration::from_secs(UNTRUSTED.timeout));
            l.steps.get_or_insert(UNTRUSTED.steps);
            l.depth.get_or_insert(UNTRUSTED.depth);
            l.memory.get_or_insert(UNTRUSTED.memory);
        }
        Some((l, others))
    }

    /// The library's quota for them. Not its deadline: that is read by an
    /// evaluation alone, not while a stylesheet is compiled or an input waited
    /// for, and an evaluation held to a quota reads no document as a stream
    /// ([`watch`] instead). Nor its memory ceiling, a count the evaluator reads:
    /// the command's [`Allocator`] is a cap, on everything (cl plan-0737).
    fn quota(&self) -> Quota {
        Quota { steps: self.steps, ..Quota::default() }
    }
}

/// The library's host under a limit on reads or on the depth of calls: the
/// depth's bound, if one is set, and no file but through [`Files`].
struct Bounded(Option<usize>);

impl xdm::host::Host for Bounded {
    fn read(&self, location: &str) -> Result<Vec<u8>, String> {
        Err(format!("{location}: not through the host"))
    }
    fn canonical(&self, location: &str) -> Option<String> {
        xdm::host::target_host().canonical(location)
    }
    fn now(&self) -> xdm::host::Now {
        xdm::host::target_host().now()
    }
    fn elapsed(&self) -> xdm::host::Moment {
        xdm::host::target_host().elapsed()
    }
    fn var(&self, name: &str) -> Option<String> {
        xdm::host::target_host().var(name)
    }
    fn deep(&self, name: &str, bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()> {
        xdm::host::target_host().deep(name, bytes, body)
    }
    fn descent_bound(&self) -> Option<usize> {
        xdm::host::target_host().descent_bound()
    }
    fn recursion_bound(&self) -> Option<usize> {
        self.0.or_else(|| xdm::host::target_host().recursion_bound())
    }
}

/// The system's allocator, held to --max-memory where that is given (cl
/// plan-0737, decision 1262): an allocation that would pass it is not made,
/// and the run ends.
struct Allocator;

/// The bytes that may be held; 0, no limit, and then nothing is counted.
static CAP: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call is System's; what is counted changes none of them
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if CAP.load(Relaxed) != 0 {
            capped::take(l.size(), 0);
        }
        System.alloc(l)
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        if CAP.load(Relaxed) != 0 {
            capped::take(l.size(), 0);
        }
        System.alloc_zeroed(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if CAP.load(Relaxed) != 0 {
            capped::give_back(l.size());
        }
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        if CAP.load(Relaxed) != 0 {
            capped::take(n, l.size());
        }
        System.realloc(p, l, n)
    }
}

/// What every thread holds, counted where there is a cap; out of the way of a
/// run that has none.
mod capped {
    use super::{AtomicIsize, AtomicUsize, Cell, Duration, OnceLock, Relaxed, CAP};

    /// The bytes held since the cap was set: below 0 where more allocated
    /// before it has been freed than held since.
    static HELD: AtomicIsize = AtomicIsize::new(0);
    /// The size of the allocation refused; 0, none yet.
    pub static REFUSED: AtomicUsize = AtomicUsize::new(0);
    /// The thread that ends the run ([`super::watch`]).
    pub static WATCH: OnceLock<std::thread::Thread> = OnceLock::new();

    thread_local! {
        /// Does this thread say why the run ends? It is never refused.
        // (const, and no destructor: the allocator may ask at any time)
        pub static ENDS_IT: Cell<bool> = const { Cell::new(false) };
    }

    /// What SIZE bytes take of the heap: glibc's chunk, so that many small
    /// allocations are counted as what they are.
    fn chunk(size: usize) -> isize {
        if size == 0 { 0 } else { (size.saturating_add(8 + 15) & !15).clamp(32, isize::MAX as usize) as isize }
    }

    #[cold]
    #[inline(never)]
    pub fn take(size: usize, instead_of: usize) {
        let more = chunk(size) - chunk(instead_of);
        let held = HELD.fetch_add(more, Relaxed).saturating_add(more);
        if more > 0 && held > 0 && held as usize > CAP.load(Relaxed) && !lifted() {
            HELD.fetch_sub(more, Relaxed);
            refuse(size)
        }
    }

    #[cold]
    #[inline(never)]
    pub fn give_back(size: usize) {
        HELD.fetch_sub(chunk(size), Relaxed);
    }

    /// glibc's malloc told to give large blocks back to the system as they are
    /// freed (its own default, until it has seen one freed: from then on it
    /// keeps up to 64 MiB of them, which would be held past the cap).
    pub fn keep_little() {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        {
            extern "C" {
                fn mallopt(param: std::ffi::c_int, value: std::ffi::c_int) -> std::ffi::c_int;
            }
            const M_MMAP_THRESHOLD: std::ffi::c_int = -3;
            // SAFETY: mallopt(3), of the libc this program is linked to
            unsafe { mallopt(M_MMAP_THRESHOLD, 128 << 10) };
        }
    }

    pub fn held() -> isize {
        HELD.load(Relaxed)
    }

    fn lifted() -> bool {
        CAP.load(Relaxed) == 0 || ENDS_IT.try_with(Cell::get).unwrap_or(false)
    }

    /// The thread that ends the run told, and this one stopped where it is: it
    /// may hold a lock that saying so would need, so it says nothing itself.
    /// Nothing here allocates.
    fn refuse(size: usize) -> ! {
        if REFUSED.compare_exchange(0, size, Relaxed, Relaxed).is_ok() {
            if let Some(w) = WATCH.get() {
                w.unpark();
            }
        }
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }
}

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

/// Whether the result is made, so that no limit ends the run any more: held
/// while one does, so a result is written whole or not at all.
static MADE: Mutex<bool> = Mutex::new(false);

fn made() {
    *MADE.lock().unwrap_or_else(|e| e.into_inner()) = true;
    CAP.store(0, Relaxed);
}

/// How long a refusal may wait to be written: the run is over whether or not
/// anybody reads standard error.
const SAID_WITHIN: Duration = Duration::from_secs(1);

/// The process ended with a refusal and status 1, whatever it is doing, when
/// TIME has passed or an allocation would pass MEMORY, MiB, unless the result
/// is [`made`] by then. Two threads, both there before either is needed (a
/// thread cannot be made where there is no memory left): one waits, one writes.
fn watch(time: Option<Duration>, memory: Option<u64>) {
    use xpath_ir::ctx::{QUOTA_CODE, QUOTA_DEADLINE, QUOTA_MEMORY};
    let start = Instant::now();
    let (say, said) = std::sync::mpsc::sync_channel::<String>(1);
    std::thread::spawn(move || {
        capped::ENDS_IT.set(true);
        if let Ok(refusal) = said.recv() {
            let _ = writeln!(std::io::stderr(), "{refusal}");
            std::process::exit(1);
        }
    });
    let waits = std::thread::spawn(move || {
        capped::ENDS_IT.set(true);
        let refusal = loop {
            let asked = capped::REFUSED.load(Relaxed);
            if let (Some(m), true) = (memory, asked != 0) {
                break format!("{QUOTA_CODE} {QUOTA_MEMORY}: {asked} bytes asked for, {} held, over the limit of {m} MiB ({} bytes)", capped::held(), m << 20);
            }
            match time.map(|t| t.saturating_sub(start.elapsed())) {
                None => std::thread::park(),
                Some(Duration::ZERO) => break format!("{QUOTA_CODE} {QUOTA_DEADLINE}: the time limit of {} s has passed", time.unwrap_or_default().as_secs_f64()),
                Some(left) => std::thread::park_timeout(left),
            }
        };
        let made = MADE.lock().unwrap_or_else(|e| e.into_inner());
        if !*made {
            let _ = say.send(refusal);
            std::thread::sleep(SAID_WITHIN);
            std::process::exit(1);
        }
    });
    let _ = capped::WATCH.set(waits.thread().clone());
    if memory.is_some() {
        capped::keep_little();
    }
    CAP.store(memory.map_or(0, |m| usize::try_from(m << 20).unwrap_or(usize::MAX)), Relaxed);
}

/// The files a query or stylesheet reads, from the file system: a `file:'
/// URI or a path.
struct Files {
    /// The files and directories that may be read, as the file system names
    /// them (None: any).
    only: Option<Vec<PathBuf>>,
    /// What was there and not under them, for the user to be told.
    refused: Mutex<Vec<PathBuf>>,
    /// The limits on evaluating it.
    quota: Quota,
}

impl Files {
    /// PATH, where it may be read: with links followed, one of [`Files::only`]
    /// or under one, and a regular file (a FIFO would be waited for, a device
    /// read for ever). Every file a query or stylesheet names is asked of here.
    fn may_read(&self, path: &str) -> Option<PathBuf> {
        let Some(only) = &self.only else { return Some(PathBuf::from(path)) };
        let real = std::fs::canonicalize(path).ok()?;
        if only.iter().any(|o| real.starts_with(o)) {
            return real.is_file().then_some(real);
        }
        if let Ok(mut refused) = self.refused.lock() {
            if !refused.contains(&real) {
                refused.push(real);
            }
        }
        None
    }
}

/// The files read in this run, as the file system names them: none may be
/// written in it (XTDE1500).
static READ: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// PATH's bytes, the file entered in [`READ`].
fn read_file(path: impl AsRef<Path>) -> std::io::Result<Vec<u8>> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    if let (Ok(p), Ok(mut read)) = (std::fs::canonicalize(path), READ.lock()) {
        read.push(p);
    }
    Ok(bytes)
}

/// PATH opened to be read as a stream, the file entered in [`READ`].
fn open_file(path: impl AsRef<Path>) -> std::io::Result<std::fs::File> {
    let path = path.as_ref();
    let f = std::fs::File::open(path)?;
    if let (Ok(p), Ok(mut read)) = (std::fs::canonicalize(path), READ.lock()) {
        read.push(p);
    }
    Ok(f)
}

fn path_of_uri(uri: &str) -> String {
    let p = uri.strip_prefix("file://").unwrap_or(uri);
    let b = p.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&p[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Resources for Files {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        read_file(self.may_read(&path_of_uri(uri))?).ok()
    }
    fn quota(&self) -> Quota {
        self.quota
    }
}

impl DocSource for Files {
    fn path_of(&self, uri: &str) -> Option<String> {
        let p = path_of_uri(uri);
        (Path::new(&p).is_file() && self.may_read(&p).is_some()).then_some(p)
    }
    fn bytes(&self, path: &str) -> Option<&[u8]> {
        // read once per run (Dyn::loaded keeps the document), kept for the
        // process's life
        read_file(self.may_read(path)?).ok().map(|v| &*Box::leak(v.into_boxed_slice()))
    }
    fn open(&self, path: &str) -> Option<Box<dyn Read>> {
        open_file(self.may_read(path)?).ok().map(|f| Box::new(f) as Box<dyn Read>)
    }
    fn uri_of(&self, path: &str) -> String {
        format!("file://{path}")
    }
}

/// The absolute `file:' URI of PATH (the current directory's when `-').
fn file_uri(path: &str) -> String {
    let p = if path == "-" { std::path::PathBuf::from("stdin.xml") } else { std::path::PathBuf::from(path) };
    let abs = std::fs::canonicalize(&p).unwrap_or_else(|_| std::env::current_dir().map(|d| d.join(&p)).unwrap_or(p));
    format!("file://{}", abs.display())
}

/// PATH's text (standard input for `-'), UTF-8 or UTF-16 with its mark.
fn read_text(path: &str) -> Result<String, XdmError> {
    let bytes = if path == "-" {
        let mut v = Vec::new();
        std::io::stdin().read_to_end(&mut v).map_err(|e| XdmError::new("FODC0002", format!("standard input: {e}")))?;
        v
    } else {
        read_file(path).map_err(|e| XdmError::new("FODC0002", format!("{path}: {e}")))?
    };
    xpath_ir::ctx::decode_text(&bytes).ok_or_else(|| XdmError::new("FODC0002", format!("{path}: not UTF-8 or UTF-16 text")))
}

/// RUN on the parser's deep stack (xpath-ir's own: its reader and evaluator
/// recurse), its error carried back as its code and message (an XdmError
/// holds an Rc and is not Send); a panic answered FOER0000.
fn on_stack<T: Send>(run: impl FnOnce() -> Result<T, XdmError> + Send) -> Result<T, XdmError> {
    // an error's name is not Send: it crosses as its parts
    let parts = |e: XdmError| (e.code, e.message, e.name.map(|n| (n.prefix.as_deref().map(str::to_string), n.namespace.as_deref().map(str::to_string), n.local.to_string())));
    let r = xpath_ir::parse::on_stack(xpath_ir::parse::STACK, move || run().map_err(parts));
    match r {
        Ok(Ok(made)) => Ok(made),
        Ok(Err((code, message, name))) => {
            let mut e = XdmError::new(&code, message);
            e.name = name.map(|(p, u, l)| Box::new(xdm::QName::new(u.as_deref(), p.as_deref(), &l)));
            Err(e)
        }
        Err(_) => Err(XdmError::new("FOER0000", "the evaluator panicked")),
    }
}

/// The library's reason it arms no quota.
fn unarmed(why: String) -> XdmError {
    XdmError::new(xpath_ir::ctx::QUOTA_CODE, why)
}

/// EXPRESSION read as XPath 3.1, planned, and evaluated with FILE's
/// document node as the context item (none: the focus absent).
fn xpath(expression: &str, file: Option<&str>, files: &Files) -> Result<String, XdmError> {
    let source = match file {
        Some(f) => Some((read_text(f)?, file_uri(f))),
        None => None,
    };
    let expression = expression.to_string();
    let run = move || -> Result<String, XdmError> {
        let ir = xpath_parse::parse_in(&expression, xpath_parse::Generation::Xpath31).map_err(|e| XdmError::new(&e.code, e.message))?;
        let json = xpath_parse::statics(&[], "").ir(&ir).map_err(|u| XdmError::new("XPST0003", format!("an expression this reader does not carry: {}", u.0)))?;
        let ir = xpath_ir::ir::Ir::decode(&json).map_err(|e| XdmError::new("XPST0003", format!("{e:?}")))?;
        let plan = xpath_ir::plan::compile(&ir, &xpath_ir::plan::StaticContext::default()).map_err(|e| match e {
            xpath_ir::plan::CompileError::Static(e) => e,
            xpath_ir::plan::CompileError::NotYet { bucket, key } => XdmError::new("XPST0017", format!("not implemented here: {bucket}: {key}")),
        })?;
        let arena = TreeArena::new();
        let mut d = Dyn::empty();
        d.arena = Some(&arena);
        d.docs = Some(files);
        d.meter.arm(files.quota).map_err(unarmed)?;
        let item = match &source {
            Some((text, uri)) => Some(Item::Node(arena.alloc(Document::parse_at(text, uri)?).root_ref())),
            None => None,
        };
        xdm::rt::current_datetime_reset();
        let value = plan.evaluate_in(item, &d)?;
        xpath_ir::serfn::serialize_declared(&value, &[("omit-xml-declaration".to_string(), "yes".to_string())])
    };
    on_stack(run)
}

/// QUERY's text run as a main module, FILE's document node its context item.
fn xquery(query: &str, base: &str, file: Option<&str>, files: &Files) -> Result<String, XdmError> {
    let source = match file {
        Some(f) => Some((read_text(f)?, file_uri(f))),
        None => None,
    };
    xpath_ir::xquery::run_main_module_limited(query, base, source.as_ref().map(|(t, u)| (t.as_str(), u.as_str())), files, files.quota).map_err(|e| {
        let (code, message) = e.split_once(' ').unwrap_or((e.as_str(), ""));
        XdmError::new(code, message.to_string())
    })
}

/// What `weft xslt' does with a conformance notice (cl plan-0727): a line on
/// stderr, nothing, or an error in the result's place.
#[derive(Clone, Copy, PartialEq)]
enum Notices {
    Said,
    Silent,
    Strict,
}

impl Notices {
    /// NOTICES said, dropped or refused; those of a run that SAID is not
    /// empty of are said already.
    fn give(self, notices: &[xpath_ir::xslt::notice::Notice], said: usize) -> Result<(), XdmError> {
        match self {
            Notices::Silent => Ok(()),
            Notices::Strict => xpath_ir::xslt::notice::strict(notices),
            Notices::Said => {
                notices.iter().skip(said).for_each(|n| eprintln!("{}: {n}", env!("CARGO_BIN_NAME")));
                Ok(())
            }
        }
    }
}

/// The stylesheet at STYLESHEET compiled by the run-time compiler and run
/// over SOURCE (none: its initial template, xsl:initial-template), its
/// principal result serialized by its output definition (empty when the
/// stylesheet wrote secondary results alone, as fn:transform leaves it out),
/// and each secondary result written by its own under OUT, once all of them
/// are made and may be. A stylesheet that declares something streamable is
/// run as it says (cl plan-0699): a source its initial mode streams is read as
/// a stream, and the principal result is written as it is made, so that an
/// error can follow some of it. Messages are written unless QUIET.
fn xslt(stylesheet: &str, source: Option<&str>, out: Option<&Out>, quiet: bool, notices: Notices, files: &Files) -> Result<Vec<u8>, XdmError> {
    let text = read_text(stylesheet)?;
    let base = file_uri(stylesheet);
    let source = source.map(str::to_string);
    let run = move || -> Result<(Vec<u8>, Vec<(String, Vec<u8>)>), XdmError> {
        use xpath_ir::xslt::transform::{run, run_in_parts, streams_source, strip, Invocation, Stream};
        let sheet = xpath_ir::xslt::compile_text(&text, &base, files)?;
        // what the compiler saw, before anything runs
        notices.give(&sheet.notices, 0)?;
        let seen = sheet.notices.len();
        let arena = TreeArena::new();
        let mut d = Dyn::empty();
        d.arena = Some(&arena);
        d.docs = Some(files);
        d.meter.arm(files.quota).map_err(unarmed)?;
        *d.xsl.messages.borrow_mut() = (!quiet).then(written_messages).transpose()?;
        let mut stream = None;
        let source_item = match &source {
            Some(f) if streams_source(&sheet, &d, None).is_ok() => {
                let input: Box<dyn Read> = if f == "-" { Box::new(std::io::stdin()) } else { Box::new(open_file(f).map_err(|e| XdmError::new("FODC0002", format!("{f}: {e}")))?) };
                stream = Some(Stream { input, uri: file_uri(f) });
                None
            }
            Some(f) => {
                let doc: &Document = arena.alloc(Document::parse_at(&read_text(f)?, &file_uri(f))?);
                Some(Item::Node(strip(&sheet, doc, &d).root_ref()))
            }
            None => None,
        };
        let template = source.is_none().then(|| format!("Q{{{}}}initial-template", xpath_ir::xslt::XSL_NS));
        let inv = Invocation { source: source_item, template, stream, ..Invocation::default() };
        xdm::rt::current_datetime_reset();
        let utf8 = sheet.output.encoding.as_deref().is_none_or(|e| e.trim().eq_ignore_ascii_case("utf-8"));
        // strict mode may yet refuse the result: it is not written as it is made
        if sheet.streams && utf8 && notices != Notices::Strict {
            let ended = std::rc::Rc::new(std::cell::Cell::new(None));
            let last = std::rc::Rc::clone(&ended);
            let out = run_in_parts(&sheet, &d, inv, false, move |t| {
                last.set(t.chars().last());
                std::io::stdout().write_all(t.as_bytes()).map_err(|e| XdmError::new("SERE0000", format!("standard output: {e}")))
            })?;
            let mut secondary = Vec::new();
            for (href, tree, params) in &out.secondary {
                secondary.push((href.clone(), octets(&xpath_ir::serfn::serialize_document_checked(tree, params)?, params)));
            }
            notices.give(&sheet.noticed(&out.notices), seen)?;
            // the line's end the whole text is given
            let end = if ended.get() == Some('\n') || ended.get().is_none() && !secondary.is_empty() { Vec::new() } else { b"\n".to_vec() };
            return Ok((end, secondary));
        }
        let mut out = run(&sheet, &d, inv)?;
        if out.output_method_by_default {
            out.params.method = sheet.output.method.clone();
        }
        let tree = out.tree.ok_or_else(|| XdmError::new("XTDE0040", "the stylesheet made no principal result"))?;
        let mut secondary = Vec::new();
        for (href, tree, params) in &out.secondary {
            secondary.push((href.clone(), octets(&xpath_ir::serfn::serialize_document_checked(tree, params)?, params)));
        }
        if !secondary.is_empty() && !out.principal_written && tree.root_ref().children().next().is_none() {
            notices.give(&sheet.noticed(&out.notices), seen)?;
            return Ok((Vec::new(), secondary));
        }
        let mut text = xpath_ir::serfn::serialize_document_checked(&tree, &out.params)?;
        notices.give(&sheet.noticed(&out.notices), seen)?;
        if !text.ends_with('\n') {
            text.push('\n');
        }
        Ok((octets(&text, &out.params), secondary))
    };
    let (principal, secondary) = on_stack(run)?;
    made();
    if !secondary.is_empty() {
        write_secondary(&secondary, out)?;
    }
    Ok(principal)
}

/// Each message written to standard error, on lines of its own, as XML with no
/// declaration: text as it is, markup as markup. What cannot be made or
/// serialized is its error in the message's place, and what cannot be written
/// is not: neither is the run's (XSLT 3.0 §23.1).
fn written_messages() -> Result<Messages, XdmError> {
    let mut xml = xpath_ir::serfn::Params::from(Vec::new())?;
    xml.omit_xml_declaration = true;
    Ok(std::rc::Rc::new(move |message| {
        let mut text = message.and_then(|tree| xpath_ir::serfn::serialize_document_checked(&tree, &xml)).unwrap_or_else(|e| format!("xsl:message: {} {}", e.code, e.message));
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let _ = std::io::stderr().write_all(text.as_bytes());
    }))
}

/// TEXT in the encoding P names, of those that are not UTF-8 the two the
/// serializer writes for: UTF-16, with its byte order mark, and ISO-8859-1.
fn octets(text: &str, p: &xpath_ir::serfn::Params) -> Vec<u8> {
    let marked = || if text.starts_with('\u{feff}') { text.to_string() } else { format!("\u{feff}{text}") };
    match p.encoding.as_deref().map(|e| e.trim().to_ascii_lowercase()).as_deref() {
        Some("utf-16" | "utf-16be") => marked().encode_utf16().flat_map(u16::to_be_bytes).collect(),
        Some("utf-16le") => marked().encode_utf16().flat_map(u16::to_le_bytes).collect(),
        Some("iso-8859-1" | "latin1") if text.trim_start_matches('\u{feff}').chars().all(|c| (c as u32) < 0x100) => text.trim_start_matches('\u{feff}').chars().map(|c| c as u8).collect(),
        _ => text.as_bytes().to_vec(),
    }
}

/// Where a stylesheet's secondary results go.
struct Out {
    directory: String,
    /// May one be written outside it?
    outside: bool,
}

/// A refusal no W3C code names, at fn:error's own (F&O 3.1 §3.1.1, an
/// unidentified error).
fn refused(what: String) -> XdmError {
    XdmError::new("FOER0000", what)
}

/// The secondary results written, or none of them: each href's file is found
/// and may be written before the first is.
fn write_secondary(made: &[(String, Vec<u8>)], out: Option<&Out>) -> Result<(), XdmError> {
    let Some(out) = out else {
        let hrefs: Vec<&str> = made.iter().map(|(h, _)| h.as_str()).collect();
        return Err(refused(format!("xsl:result-document made {} with nowhere to put {}: name a directory with -o", hrefs.join(", "), if made.len() == 1 { "it" } else { "them" })));
    };
    let directory = std::fs::create_dir_all(&out.directory).and_then(|_| std::fs::canonicalize(&out.directory)).map_err(|e| refused(format!("-o {}: {e}", out.directory)))?;
    let mut files: Vec<PathBuf> = Vec::new();
    for (href, _) in made {
        let file = file_of(href, &directory)?;
        if !out.outside && !file.starts_with(&directory) {
            return Err(refused(format!("xsl:result-document: {href} is {}, outside {} (--allow-outside writes it)", file.display(), directory.display())));
        }
        if files.contains(&file) {
            return Err(XdmError::new("XTDE1490", format!("two results at {}", file.display())));
        }
        if let Some(f) = files.iter().find(|f| f.starts_with(&file) || file.starts_with(f)) {
            return Err(refused(format!("xsl:result-document: {} and {} cannot both be files", f.display(), file.display())));
        }
        if READ.lock().is_ok_and(|read| read.contains(&file)) {
            return Err(XdmError::new("XTDE1500", format!("{} was read in this transformation and may not be written", file.display())));
        }
        files.push(file);
    }
    for (file, (_, bytes)) in files.iter().zip(made) {
        file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(file, bytes)).map_err(|e| refused(format!("{}: {e}", file.display())))?;
    }
    Ok(())
}

/// The file HREF names, resolved against DIRECTORY (XSLT 3.0 §25.1: `If it is
/// relative, then it is resolved against the base output URI'), as the file
/// system will have it: percent-escapes read, then `.' and `..' taken away,
/// then the links of what is there already followed, so no spelling of a
/// place outside DIRECTORY looks like one inside it.
fn file_of(href: &str, directory: &Path) -> Result<PathBuf, XdmError> {
    let mut base = String::from("file://");
    for b in directory.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            base.push(b as char);
        } else {
            base.push_str(&format!("%{b:02X}"));
        }
    }
    base.push('/');
    let uri = xdm::rt::resolve_reference(href, &base);
    let local = uri.strip_prefix("file:").map(|p| p.strip_prefix("//localhost/").map_or(p.to_string(), |p| format!("///{p}")));
    let path = match local.as_deref() {
        Some(p) if p.starts_with("///") || (p.starts_with('/') && !p.starts_with("//")) => path_of_uri(p.strip_prefix("//").unwrap_or(p)),
        _ => return Err(refused(format!("xsl:result-document: {href} is {uri}, which is not a file here"))),
    };
    let mut plain = PathBuf::new();
    for c in Path::new(&path).components() {
        if c == Component::ParentDir {
            plain.pop();
        } else if c != Component::CurDir {
            plain.push(c);
        }
    }
    // the part that exists, its links followed; what is below it is to be made
    let there = plain.ancestors().find(|a| std::fs::symlink_metadata(a).is_ok()).unwrap_or(Path::new("/"));
    let real = std::fs::canonicalize(there).map_err(|e| refused(format!("xsl:result-document: {href}: {}: {e}", there.display())))?;
    let rest = plain.strip_prefix(there).unwrap_or(Path::new(""));
    let file = if rest.as_os_str().is_empty() { real } else { real.join(rest) };
    if path.ends_with('/') || path.contains('\0') || file.is_dir() {
        return Err(refused(format!("xsl:result-document: {href} does not name a file")));
    }
    Ok(file)
}

/// `weft xslt's arguments: its options, wherever they stand, and the one or
/// two files; then whether it is --quiet, and what is done with a notice.
fn xslt_arguments<'a>(args: &[&'a str]) -> Option<(Vec<&'a str>, Option<Out>, bool, Notices)> {
    let (mut files, mut directory, mut outside, mut quiet, mut notices) = (Vec::new(), None, false, false, Notices::Said);
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match *a {
            "-o" if directory.is_none() => directory = Some(rest.next().filter(|d| !d.is_empty())?.to_string()),
            "--allow-outside" => outside = true,
            "--quiet" => quiet = true,
            "--no-notices" if notices == Notices::Said => notices = Notices::Silent,
            "--strict-conformance" if notices == Notices::Said => notices = Notices::Strict,
            f if f != "-" && f.starts_with('-') => return None,
            f => files.push(f),
        }
    }
    if !(1..=2).contains(&files.len()) || (outside && directory.is_none()) {
        return None;
    }
    Some((files, directory.map(|directory| Out { directory, outside }), quiet, notices))
}

fn misused() -> ExitCode {
    eprintln!("{}", usage());
    ExitCode::from(2)
}

/// The subcommand A run over FILES; None for a usage error.
fn run(a: &[&str], files: &Files) -> Option<Result<Vec<u8>, XdmError>> {
    let line = |text: String| if text.ends_with('\n') { text.into_bytes() } else { (text + "\n").into_bytes() };
    Some(match a {
        ["xpath", expression] => xpath(expression, None, files).map(line),
        ["xpath", expression, file] => xpath(expression, Some(file), files).map(line),
        ["xquery", "-e", text, rest @ ..] if rest.len() <= 1 => xquery(text, &file_uri("query.xq"), rest.first().copied(), files).map(line),
        ["xquery", query, rest @ ..] if rest.len() <= 1 => match read_text(query) {
            Ok(text) => xquery(&text, &file_uri(query), rest.first().copied(), files).map(line),
            Err(e) => Err(e),
        },
        ["xslt", rest @ ..] => {
            let (sheets, out, quiet, notices) = xslt_arguments(rest)?;
            xslt(sheets[0], sheets.get(1).copied(), out.as_ref(), quiet, notices, files)
        }
        _ => return None,
    })
}

/// The files A names as arguments, which are read whatever the limits.
fn named<'a>(a: &[&'a str]) -> Vec<&'a str> {
    match a {
        ["xpath", _, rest @ ..] | ["xquery", "-e", _, rest @ ..] | ["xquery", rest @ ..] => rest.to_vec(),
        ["xslt", rest @ ..] => xslt_arguments(rest).map_or(Vec::new(), |(files, ..)| files),
        _ => Vec::new(),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["--version"] | ["-V"] => {
            println!("{} {} ({})", env!("CARGO_BIN_NAME"), env!("CARGO_PKG_VERSION"), env!("CARGO_PKG_NAME"));
            return ExitCode::SUCCESS;
        }
        ["--help"] | ["-h"] => {
            println!("{}", usage());
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    let Some((limits, a)) = Limits::from(&a) else { return misused() };
    let mut files = Files { only: None, refused: Mutex::new(Vec::new()), quota: limits.quota() };
    if let Some(directories) = &limits.read {
        // a named file that is not there is an error where it is read
        let mut only: Vec<PathBuf> = named(&a).into_iter().filter_map(|f| std::fs::canonicalize(f).ok()).filter(|f| f.is_file()).collect();
        for d in directories {
            match std::fs::canonicalize(d).and_then(|real| std::fs::read_dir(&real).map(|_| real)) {
                Ok(real) => only.push(real),
                Err(e) => {
                    eprintln!("--read {d}: {e}");
                    return ExitCode::from(2);
                }
            }
        }
        files.only = Some(only);
    }
    if limits.timeout.is_some() || limits.memory.is_some() {
        watch(limits.timeout, limits.memory);
    }
    let result = if limits.depth.is_some() || limits.read.is_some() {
        xdm::host::with_host(std::sync::Arc::new(Bounded(limits.depth)), || run(&a, &files))
    } else {
        run(&a, &files)
    };
    made();
    match result {
        None => misused(),
        Some(Ok(bytes)) => {
            let _ = std::io::stdout().lock().write_all(&bytes);
            ExitCode::SUCCESS
        }
        Some(Err(e)) => {
            // strict mode's code, in this implementation's own namespace, in full
            match e.name.as_ref().and_then(|n| n.namespace.as_deref()).filter(|u| *u == xpath_ir::xslt::notice::ERROR_NS) {
                Some(uri) => eprintln!("Q{{{uri}}}{} {}", e.code, e.message),
                None => eprintln!("{} {}", e.code, e.message),
            }
            for f in files.refused.lock().iter().flat_map(|r| r.iter().take(5)) {
                eprintln!("not read, outside what may be: {f:?}");
            }
            ExitCode::from(1)
        }
    }
}
