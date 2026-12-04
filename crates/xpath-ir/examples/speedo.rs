//! cl plan-0600 (decision 1013; cl plan-0592's bench, route A alone): one
//! XT-Speedo case through the run-time compiler.
//!
//!   cargo run --release -p weft-xpath-ir --features xslt --example speedo -- CASES.tsv OUT RUNS NAME
//!
//! CASES.tsv is cl plan-0592's (name, stylesheet, source or -, initial
//! template or -, schema or -); the case NAME is run RUNS times, the best
//! by total kept, one row on stdout: `A', the name, the status, then ms,
//! bytes allocated and allocations per stage (compile: the stylesheet read
//! and compiled; parse: the source; transform; serialise), then the error;
//! the first run's result to OUT/A/NAME.out. Bytes are every allocation's
//! (xdm::metered::allocated: a reallocation's whole new size), on the one
//! thread the case runs on. The transform's key comparisons
//! (xdm::metered::comparisons: each op:same-key and grouping comparison)
//! on stderr, `COMPARISONS NAME N' for the best run (cl plan-0615), and the
//! transform's instructions retired (the process's, macOS proc_pid_rusage
//! as cl's perf-ratchet reads it; the case's thread the only busy one),
//! `INSTRUCTIONS NAME N' (cl plan-0621).
//!
//! With SPEEDO_TRUST_EXTERNAL set, the file system is opened for each run
//! (xdm::dtd::with_file_system), so external entities are read (cl plan-0729).
//!
//! With SPEEDO_SITES=BYTES the allocator also takes the stack once every
//! BYTES allocated on that thread and, after the runs, prints the frames of
//! this workspace's crates under each sample, heaviest first — the
//! allocation sites by bytes (build with debug line tables for the names:
//! CARGO_PROFILE_RELEASE_DEBUG=line-tables-only).
use std::alloc::{GlobalAlloc, Layout};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Instant;
use xdm::arena::TreeArena;
use xdm::metered::{allocated, comparisons, Counting};
use xdm::rt::Item;
use xdm::{Document, XdmError};
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::transform::{run, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};

thread_local! {
    // the sampler's state on this thread: bytes to the next sample (0: off),
    // inside a sample, the samples taken
    static NEXT: Cell<u64> = const { Cell::new(0) };
    static INSIDE: Cell<bool> = const { Cell::new(false) };
    static SAMPLES: RefCell<Vec<std::backtrace::Backtrace>> = const { RefCell::new(Vec::new()) };
}
static mut EVERY: u64 = 0;

fn sample(bytes: usize) {
    // SAFETY: EVERY is written once, before the case's thread starts
    let every = unsafe { EVERY };
    if every == 0 || INSIDE.try_with(Cell::get).unwrap_or(true) {
        return;
    }
    let due = NEXT.try_with(|n| {
        let left = n.get().saturating_sub(bytes as u64);
        n.set(if left == 0 { every } else { left });
        left == 0
    });
    if due == Ok(true) {
        INSIDE.with(|i| i.set(true));
        let b = std::backtrace::Backtrace::force_capture();
        SAMPLES.with(|s| s.borrow_mut().push(b));
        INSIDE.with(|i| i.set(false));
    }
}

struct Sampling;
unsafe impl GlobalAlloc for Sampling {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        sample(l.size());
        Counting.alloc(l)
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        sample(l.size());
        Counting.alloc_zeroed(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        Counting.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        sample(n);
        Counting.realloc(p, l, n)
    }
}
#[global_allocator]
static A: Sampling = Sampling;

#[derive(Clone, Copy, Default)]
struct Stage(f64, u64, u64, u64, u64);

#[cfg(target_os = "macos")]
extern "C" {
    fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
}

/// Instructions this process has retired (RUSAGE_INFO_V4's ri_instructions), 0 when unread.
fn instructions() -> u64 {
    #[cfg(target_os = "macos")]
    {
        let mut b = [0u64; 37];
        // SAFETY: RUSAGE_INFO_V4 fits in 37 words
        if unsafe { proc_pid_rusage(std::process::id() as i32, 4, b.as_mut_ptr()) } == 0 {
            return b[31];
        }
    }
    0
}

fn staged<T>(s: &mut Stage, f: impl FnOnce() -> T) -> T {
    let ((b, c), k, i, t) = (allocated(), comparisons(), instructions(), Instant::now());
    let v = f();
    let ((b2, c2), k2, i2) = (allocated(), comparisons(), instructions());
    *s = Stage(t.elapsed().as_secs_f64() * 1000.0, b2 - b, c2 - c, k2 - k, i2 - i);
    v
}

struct Fs;
fn path_of_uri(uri: &str) -> String {
    uri.strip_prefix("file://").unwrap_or(uri).replace("%20", " ")
}
impl Resources for Fs {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        std::fs::read(path_of_uri(uri)).ok()
    }
}
impl DocSource for Fs {
    fn path_of(&self, uri: &str) -> Option<String> {
        let p = path_of_uri(uri);
        std::path::Path::new(&p).is_file().then_some(p)
    }
    fn bytes(&self, path: &str) -> Option<&[u8]> {
        std::fs::read(path).ok().map(|v| &*Box::leak(v.into_boxed_slice()))
    }
    fn uri_of(&self, path: &str) -> String {
        format!("file://{path}")
    }
}
static FS: Fs = Fs;

fn text_of(path: &str) -> Result<String, XdmError> {
    let b = std::fs::read(path).map_err(|e| XdmError::new("FODC0002", e.to_string()))?;
    weft_xpath_ir::xslt::compile::decode(&b).ok_or_else(|| XdmError::new("FODC0002", "not text"))
}

/// One run: (stages, the result).
fn run_a(sheet_path: &str, source: &str, template: &str) -> Result<([Stage; 4], String), XdmError> {
    let mut st = [Stage::default(); 4];
    let sheet = staged(&mut st[0], || -> Result<_, XdmError> {
        let text = text_of(sheet_path)?;
        compile_text(&text, &format!("file://{sheet_path}"), &FS)
    })?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&FS);
    let src = staged(&mut st[1], || -> Result<_, XdmError> {
        if source == "-" {
            return Ok(None);
        }
        let doc = Document::parse_at(&text_of(source)?, &format!("file://{source}"))?;
        let doc: &Document = arena.alloc(doc);
        Ok(Some(Item::Node(weft_xpath_ir::xslt::transform::strip(&sheet, doc, &d).root_ref())))
    })?;
    let inv = Invocation { source: src, template: (template != "-").then(|| template.to_string()), ..Invocation::default() };
    xdm::rt::current_datetime_reset();
    let out = staged(&mut st[2], || run(&sheet, &d, inv))?;
    let text = staged(&mut st[3], || {
        let doc = out.tree.as_ref().expect("a tree");
        weft_xpath_ir::serfn::serialize_document_checked(doc, &out.params)
    })?;
    Ok((st, text))
}

/// The samples' frames in this workspace's crates, heaviest first.
fn report_sites(every: u64) {
    // no sample while the samples are resolved: the resolver's lock is held
    INSIDE.with(|i| i.set(true));
    let samples = SAMPLES.with(|s| std::mem::take(&mut *s.borrow_mut()));
    let mut by: HashMap<String, u64> = HashMap::new();
    let mut leaf: HashMap<String, u64> = HashMap::new();
    // SPEEDO_UNDER=A,B,…: the share of the samples whose stack has a frame
    // whose file and line contain each
    let unders: Vec<String> = std::env::var("SPEEDO_UNDER").map(|v| v.split(',').map(String::from).collect()).unwrap_or_default();
    let mut under = vec![0u64; unders.len()];
    for (i, b) in samples.iter().enumerate() {
        let text = b.to_string();
        if i == 0 && std::env::var("SPEEDO_RAW").is_ok() {
            eprintln!("{text}");
        }
        // each frame's name line, then its `at FILE:LINE:COL' line: the
        // frames in this workspace's kernel crates, by file and line
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let frames: Vec<String> = lines
            .windows(2)
            .filter_map(|w| {
                let at = w[1].strip_prefix("at ")?;
                let at = &at[at.find("/crates/")? + "/crates/".len()..];
                let name = w[0].split_once(": ").map_or(w[0], |(_, n)| n);
                let at = at.rsplit_once(':').map_or(at, |(a, _)| a);
                (!at.starts_with("xpath-ir/examples") && !at.starts_with("xdm/src/metered")).then(|| format!("{at} {name}"))
            })
            .collect();
        for (k, u) in unders.iter().enumerate() {
            if frames.iter().any(|f| f.contains(u.as_str())) {
                under[k] += every;
            }
        }
        *leaf.entry(frames.first().cloned().unwrap_or_else(|| "(none)".into())).or_default() += every;
        *by.entry(frames.iter().take(6).cloned().collect::<Vec<_>>().join(" < ")).or_default() += every;
    }
    let print = |title: &str, m: HashMap<String, u64>| {
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        let total: u64 = v.iter().map(|x| x.1).sum();
        eprintln!("SITES {title}: {} samples of {every} bytes, {total} bytes", samples.len());
        for (k, n) in v.iter().take(12) {
            eprintln!("  {:5.1}%  {n:>14}  {k}", *n as f64 * 100.0 / total.max(1) as f64);
        }
    };
    for (u, n) in unders.iter().zip(&under) {
        eprintln!("SITES under {u}: {n} bytes of {}, {:.1}%", samples.len() as u64 * every, *n as f64 * 100.0 / (samples.len() as u64 * every).max(1) as f64);
    }
    print("innermost frame", leaf);
    print("six innermost frames", by);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (cases, out, runs, name) = (a[1].clone(), a[2].clone(), a[3].parse::<usize>().unwrap(), a[4].clone());
    let every: u64 = std::env::var("SPEEDO_SITES").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    // SAFETY: before any other thread reads it
    unsafe { EVERY = every };
    let all = std::fs::read_to_string(&cases).expect("CASES.tsv");
    let row: Vec<String> = all.lines().map(|l| l.split('\t').map(String::from).collect::<Vec<_>>()).find(|f| f[0] == name).expect("the case");
    let child = std::thread::Builder::new().stack_size(weft_xpath_ir::parse::STACK).spawn(move || {
        let _ = NEXT.try_with(|n| n.set(every));
        let mut best: Option<(f64, [Stage; 4])> = None;
        let mut first: Option<String> = None;
        // SPEEDO_TRUST_EXTERNAL: the file system opened for the run, so a
        // stylesheet's or source's external entities are read, as Saxon reads
        // them by default (cl plan-0729: XT-Speedo docbook-tests-001's
        // autoidx.xsl reads ../common/entities.ent)
        let trust = std::env::var("SPEEDO_TRUST_EXTERNAL").is_ok();
        for _ in 0..runs {
            let r = if trust { xdm::dtd::with_file_system(|| run_a(&row[1], &row[2], &row[3])) } else { run_a(&row[1], &row[2], &row[3]) };
            match r {
                Ok((st, text)) => {
                    let total: f64 = st.iter().map(|s| s.0).sum();
                    if best.as_ref().map_or(true, |b| total < b.0) {
                        best = Some((total, st));
                    }
                    first.get_or_insert(text);
                }
                Err(e) => {
                    println!("A\t{}\terror\t{}", row[0], format!("{} {}", e.code, e.message).replace(['\t', '\n'], " ").chars().take(200).collect::<String>());
                    return;
                }
            }
        }
        let (_, st) = best.expect("a run");
        let dir = format!("{out}/A");
        std::fs::create_dir_all(&dir).expect("OUT");
        std::fs::write(format!("{dir}/{}.out", row[0]), first.unwrap()).expect("the result");
        let cols: Vec<String> = st.iter().map(|s| format!("{:.2}\t{}\t{}", s.0, s.1, s.2)).collect();
        println!("A\t{}\tok\t{}", row[0], cols.join("\t"));
        eprintln!("COMPARISONS {} {}", row[0], st[2].3);
        eprintln!("INSTRUCTIONS {} {}", row[0], st[2].4);
        if every > 0 {
            report_sites(every);
        }
    });
    child.expect("a thread").join().unwrap_or_else(|_| println!("A\t{}\tpanic", a[4]));
}
