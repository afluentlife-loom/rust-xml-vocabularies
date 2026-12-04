//! The host the kernel asks (cl plan-0559, decision 916). Every file,
//! environment variable, clock reading and thread the kernel crates'
//! library code uses goes through [`Host`], so the kernel is one code on
//! every target and each target's host answers for it — the core asks the
//! host, and WASI is one host, a page's JavaScript another (decision 893).
//!
//! Five hooks: a RESOLVER ([`Host::read`], [`Host::canonical`]) for the
//! documents, entities and subsets the kernel has resolved to a location; a
//! CLOCK ([`Host::now`], the current instant and the implicit timezone,
//! which the kernel pins for a query — F&O 3.1 §15.3, §15.6; and
//! [`Host::elapsed`], a monotonic reading for deadlines); an ENVIRONMENT
//! ([`Host::var`]); and a RECURSION STRATEGY ([`Host::deep`], a body run
//! with a parser-sized stack, and [`Host::descent_bound`], the depth past
//! which the parser's descent refuses a text); and since cl plan-0573 a
//! WRITER ([`Host::writer`]), where fn:put's documents go — none unless the
//! host grants one, so a put is refused by name where storage is not given.
//!
//! The target's own host answers when no other is installed: on a target
//! with threads, std's file system, clock and environment and a thread of
//! the asked size (the kernel as it was); on wasm32-wasip1 the same with
//! the body on the caller's stack, which .cargo/config.toml sizes there
//! (WASI preview 1 has no threads; cl plan-0234); on wasm32-unknown-unknown
//! a host over raw imports from the module `xdm_host`, which the page's
//! JavaScript answers (tools/js-run.mjs is one such answerer), the body on
//! the caller's stack and the descent bounded by [`PAGE_DESCENT`]. A body
//! may run under another host ([`with_host`]: a cell's resolver that
//! refuses, a fixed clock), and [`deep`] carries the host into the thread
//! it makes, so the evaluation sees one host throughout.

use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// The host's current instant: whole seconds from 1970-01-01T00:00:00Z
/// and the implicit timezone, in minutes east of UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub unix_seconds: i64,
    pub implicit_timezone: i16,
}

/// A monotonic reading: nanoseconds from an origin of the host's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Moment(pub u64);

impl Moment {
    /// The moment D after this one.
    pub fn after(self, d: Duration) -> Moment {
        Moment(self.0.saturating_add(d.as_nanos().min(u64::MAX as u128) as u64))
    }

    /// The time from EARLIER to this moment (none when EARLIER is later).
    pub fn since(self, earlier: Moment) -> Duration {
        Duration::from_nanos(self.0.saturating_sub(earlier.0))
    }
}

/// What the kernel asks of its host. Each method is one hook; a host that
/// cannot answer one refuses (the resolver) or answers none (the
/// environment, a canonical form).
pub trait Host: Send + Sync {
    /// The resolver: the bytes at LOCATION, a location the kernel has
    /// resolved (a file path); Err the host's reason it gives none.
    fn read(&self, location: &str) -> Result<Vec<u8>, String>;
    /// The resolver: LOCATION's canonical form (links resolved), if the
    /// host has one.
    fn canonical(&self, location: &str) -> Option<String>;
    /// The clock: the current instant and the implicit timezone.
    fn now(&self) -> Now;
    /// The clock: a monotonic reading, for deadlines.
    fn elapsed(&self) -> Moment;
    /// The environment: variable NAME's value, if it has one.
    fn var(&self, name: &str) -> Option<String>;
    /// The recursion strategy: BODY run with BYTES of stack — on a thread
    /// of that size (NAME its name, "" none), or on the caller's stack —
    /// told which (true: a stack of its own). A panic in BODY on a thread
    /// of its own is the Err.
    fn deep(&self, name: &str, bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()>;
    /// The recursion strategy: the production depth past which the
    /// parser's descent refuses a text, where the stack it runs on is too
    /// small to take what a thread of its own would; None, no bound.
    fn descent_bound(&self) -> Option<usize>;
    /// The recursion strategy (cl plan-0627, decision 1057): the depth of
    /// template, xsl:function and function-item calls past which the next
    /// is refused (XPDY0130 `recursion-depth'), where the stack the
    /// evaluation runs on cannot be read — libxslt's xsltMaxDepth's place,
    /// which a host may also set where it can; None, the default, no
    /// bound but the stack's headroom ([`stack_low`]).
    fn recursion_bound(&self) -> Option<usize> {
        None
    }
    /// The writer (cl plan-0573, decision 959): where fn:put's documents go
    /// (XQUF 3.0 §8.1.12 upd:put). Storage is the host's to grant, never a
    /// default (cl plan-0433 F3): None, the default, is no writer, and a put
    /// is refused by name before anything is edited.
    fn writer(&self) -> Option<&dyn Writer> {
        None
    }
}

/// A host's writer (cl plan-0573): what it admits, and the write.
pub trait Writer: Send + Sync {
    /// Does the host admit a document stored at LOCATION (a put's resolved
    /// URI)? One it does not is FODC0016 (the receiver's, before any edit
    /// reaches the trees).
    fn admits(&self, location: &str) -> bool;
    /// TEXT stored at LOCATION, admitted; Err the host's reason it was not.
    fn write(&self, location: &str, text: &str) -> Result<(), String>;
}

/// The descent's bound on a page (the JavaScript host): the production
/// depth past which xquery-parser refuses a text (XPST0003, by this name)
/// rather than overflow the stack a page's main thread has — V8's own,
/// about 1 MB, which the page cannot raise. Measured (cl plan-0559 S2) on
/// node's default main-thread stack, wasm32-unknown-unknown: a text read
/// and evaluated there overflows past 1,149 to 1,240 productions, whatever
/// its shape (a release build under V8's optimising tier, the least);
/// this bound leaves a fifth of that. No QT3 or QT4 text descends past
/// 372.
pub const PAGE_DESCENT: usize = 900;

/// The read IR's bound on a page, where the descent is bounded: the
/// nesting past which xquery-parser refuses a text (XPST0003, by this
/// name). A chain the descent reads flat — `1 + 1 + …', `- - … 1',
/// `… => f() => f()' — nests its IR one level a link, and the planner and
/// the evaluator recurse over that nesting: measured as [`PAGE_DESCENT`]
/// was, the shallowest overflow is the arrow chain's at 796; this bound
/// leaves a quarter. No QT3 or QT4 text's IR nests past 129.
pub const PAGE_NESTING: usize = 600;

/// The recursion's bound on a page (the JavaScript host; cl plan-0627,
/// decision 1057): the depth of template, xsl:function and function-item
/// calls past which the next is refused, XPDY0130 `recursion-depth',
/// rather than overflow V8's stack, which wasm frames run on and the page
/// cannot read or raise; and under WASI, where the runtime's stack is as
/// unreadable. Measured (cl plan-0627 S1) on node's default main-thread
/// stack, wasm32-unknown-unknown in the js profile, the deepest call chain
/// that still answered: an xsl:function's 446 (`if ($n le 0) then 0 else
/// f:down($n - 1) + 1', the shallowest), an inline function item's 979,
/// dbtail's template rule 1,046, xsl:call-template's 1,064, the built-in
/// rule's 1,315; this bound leaves a fifth under the shallowest.
pub const PAGE_RECURSION: usize = 350;

thread_local! {
    // the host a body runs under (with_host), None: the target's own
    static CURRENT: RefCell<Option<Arc<dyn Host>>> = const { RefCell::new(None) };
}

/// The host installed on this thread, if any ([`with_host`]).
pub fn installed() -> Option<Arc<dyn Host>> {
    CURRENT.try_with(|c| c.borrow().clone()).unwrap_or(None)
}

/// BODY run with HOST answering the kernel on this thread (and on the
/// threads [`deep`] makes for it); the host it replaced restored after, a
/// panic included.
pub fn with_host<T>(host: Arc<dyn Host>, body: impl FnOnce() -> T) -> T {
    with_installed(Some(host), body)
}

fn with_installed<T>(host: Option<Arc<dyn Host>>, body: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<dyn Host>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let before = self.0.take();
            let _ = CURRENT.try_with(|c| *c.borrow_mut() = before);
        }
    }
    let _restore = Restore(CURRENT.with(|c| std::mem::replace(&mut *c.borrow_mut(), host)));
    body()
}

/// F asked of the host answering on this thread.
fn ask<R>(f: impl FnOnce(&dyn Host) -> R) -> R {
    match installed() {
        Some(h) => f(&*h),
        None => f(target_host()),
    }
}

/// The resolver's bytes at LOCATION (a path, or a path's string).
pub fn read(location: impl AsRef<Path>) -> Result<Vec<u8>, String> {
    let at = location.as_ref().to_string_lossy();
    ask(|h| h.read(&at))
}

/// The resolver's text at LOCATION: its bytes as UTF-8, else Err (as
/// std::fs::read_to_string words it).
pub fn read_text(location: impl AsRef<Path>) -> Result<String, String> {
    String::from_utf8(read(location)?).map_err(|_| "stream did not contain valid UTF-8".to_string())
}

/// The resolver's canonical form of LOCATION.
pub fn canonical(location: impl AsRef<Path>) -> Option<String> {
    let at = location.as_ref().to_string_lossy();
    ask(|h| h.canonical(&at))
}

/// The clock's current instant (unpinned: the kernel pins it, rt::dates).
pub fn now() -> Now {
    ask(|h| h.now())
}

/// The clock's monotonic reading.
pub fn elapsed() -> Moment {
    ask(|h| h.elapsed())
}

/// The environment's variable NAME.
pub fn var(name: &str) -> Option<String> {
    ask(|h| h.var(name))
}

/// Whether the host's writer admits LOCATION; None when the host has no
/// writer (cl plan-0573).
pub fn admits(location: &str) -> Option<bool> {
    ask(|h| h.writer().map(|w| w.admits(location)))
}

/// TEXT stored at LOCATION by the host's writer; None when it has none.
pub fn write(location: &str, text: &str) -> Option<Result<(), String>> {
    ask(|h| h.writer().map(|w| w.write(location, text)))
}

/// Has the host a writer (cl plan-0573)?
pub fn has_writer() -> bool {
    ask(|h| h.writer().is_some())
}

/// The descent's bound, if the host sets one.
pub fn descent_bound() -> Option<usize> {
    ask(|h| h.descent_bound())
}

/// The recursion's depth bound, if the host sets one (cl plan-0627).
pub fn recursion_bound() -> Option<usize> {
    ask(|h| h.recursion_bound())
}

/// The lowest address of the calling thread's stack, where the target
/// tells it (cl plan-0627, decision 1057): natively the thread's own
/// bounds from its pthread interface (macOS and iOS
/// pthread_get_stackaddr_np and pthread_get_stacksize_np, Linux and Android
/// pthread_getattr_np), whatever thread the host runs the kernel on; on
/// wasm32 the linear-memory stack's floor, address 0 (rustc links the
/// stack first, so an overflow there traps at the bottom of memory: cl
/// plan-0627 S1, `memory access out of bounds' on wasm32-wasip1) — the
/// stack wasm frames keep their addressed locals on, not the engine's own
/// native stack, which [`Host::recursion_bound`] answers for. None
/// elsewhere.
pub fn stack_low() -> Option<usize> {
    stack::low()
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod stack {
    extern "C" {
        fn pthread_self() -> usize;
        fn pthread_get_stackaddr_np(thread: usize) -> *mut u8;
        fn pthread_get_stacksize_np(thread: usize) -> usize;
    }

    pub fn low() -> Option<usize> {
        // SAFETY: both read the calling thread's own attributes; the
        // address is the stack's top, the stack below it
        let (top, size) = unsafe {
            let t = pthread_self();
            (pthread_get_stackaddr_np(t) as usize, pthread_get_stacksize_np(t))
        };
        top.checked_sub(size).filter(|_| size > 0)
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod stack {
    /// pthread_attr_t, larger than any libc's (glibc's 56 or 64 bytes,
    /// musl's 56, bionic's 24 or 56) and as aligned.
    #[repr(C, align(16))]
    struct Attr([u8; 128]);

    extern "C" {
        fn pthread_self() -> usize;
        fn pthread_getattr_np(thread: usize, attr: *mut Attr) -> i32;
        fn pthread_attr_getstack(attr: *const Attr, addr: *mut *mut u8, size: *mut usize) -> i32;
        fn pthread_attr_destroy(attr: *mut Attr) -> i32;
    }

    pub fn low() -> Option<usize> {
        let mut attr = Attr([0; 128]);
        let (mut addr, mut size) = (std::ptr::null_mut(), 0usize);
        // SAFETY: the attributes are the calling thread's, initialised by
        // pthread_getattr_np before they are read and destroyed after
        unsafe {
            if pthread_getattr_np(pthread_self(), &mut attr) != 0 {
                return None;
            }
            let r = pthread_attr_getstack(&attr, &mut addr, &mut size);
            pthread_attr_destroy(&mut attr);
            (r == 0 && size > 0).then_some(addr as usize)
        }
    }
}

#[cfg(target_family = "wasm")]
mod stack {
    pub fn low() -> Option<usize> {
        Some(0)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "linux", target_os = "android", target_family = "wasm")))]
mod stack {
    pub fn low() -> Option<usize> {
        None
    }
}

/// F run by the host's recursion strategy with BYTES of stack (NAME the
/// thread's name, "" none), told whether the stack is its own; the host
/// answering here answers there too. Err: F panicked on a thread of its
/// own (on the caller's stack a panic is the caller's).
pub fn deep<T: Send>(name: &str, bytes: usize, f: impl FnOnce(bool) -> T + Send) -> std::thread::Result<T> {
    let host = installed();
    let carried = host.clone();
    // the file system's opening for external entities goes with the body to
    // a thread of its own, as the host does (crate::dtd::with_file_system;
    // cl plan-0729: a stylesheet module parsed here read none until then)
    let file_system = crate::dtd::file_system_open();
    let mut f = Some(f);
    let mut out = None;
    let mut body = |own: bool| {
        if let Some(f) = f.take() {
            out = Some(with_installed(carried.clone(), || crate::dtd::with_file_system_if(file_system, || f(own))));
        }
    };
    match &host {
        Some(h) => h.deep(name, bytes, &mut body)?,
        None => target_host().deep(name, bytes, &mut body)?,
    }
    Ok(out.expect("the recursion strategy ran its body"))
}

/// The target's own host: what answers when no other is installed, and
/// what a host that answers some hooks itself may hand the rest to.
pub fn target_host() -> &'static dyn Host {
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    return &StdHost;
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    {
        js::report_panics();
        &js::JsHost
    }
}

/// std's host: the file system, the system clock, the process's
/// environment, and a thread of the asked size — or, on wasm32-wasip1,
/// which has no threads, the caller's stack (cl plan-0234). The implicit
/// timezone UTC, as the engine's (*DEFAULT-IMPLICIT-TIMEZONE-MINUTES* 0).
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
pub struct StdHost;

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
impl Host for StdHost {
    fn read(&self, location: &str) -> Result<Vec<u8>, String> {
        std::fs::read(location).map_err(|e| e.to_string())
    }

    fn canonical(&self, location: &str) -> Option<String> {
        std::fs::canonicalize(location).ok().map(|p| p.to_string_lossy().into_owned())
    }

    fn now(&self) -> Now {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        Now { unix_seconds: secs, implicit_timezone: 0 }
    }

    fn elapsed(&self) -> Moment {
        static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let origin = *ORIGIN.get_or_init(std::time::Instant::now);
        Moment(std::time::Instant::now().duration_since(origin).as_nanos().min(u64::MAX as u128) as u64)
    }

    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn deep(&self, name: &str, bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()> {
        #[cfg(target_os = "wasi")]
        {
            let _ = (name, bytes);
            body(false);
            Ok(())
        }
        #[cfg(not(target_os = "wasi"))]
        std::thread::scope(|s| {
            let b = std::thread::Builder::new().stack_size(bytes);
            let b = if name.is_empty() { b } else { b.name(name.to_string()) };
            b.spawn_scoped(s, move || body(true)).expect("a thread with the asked stack").join()
        })
    }

    fn descent_bound(&self) -> Option<usize> {
        None
    }

    // under WASI the engine's own stack, which wasm frames run on, is the
    // runtime's and unreadable, as a page's is (cl plan-0627)
    fn recursion_bound(&self) -> Option<usize> {
        cfg!(target_os = "wasi").then_some(PAGE_RECURSION)
    }
}

/// The page's host: raw imports from the module `xdm_host`, answered by
/// the page's JavaScript (no binding generator). A string or bytes the
/// JavaScript answers with are STAGED there: the import returns their
/// length n (n >= 0), or -(m + 1) for a refusal whose message is m bytes
/// (-1: none), and `take` copies what is staged into the kernel's memory.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod js {
    use super::{Host, Moment, Now, PAGE_DESCENT, PAGE_RECURSION};

    #[link(wasm_import_module = "xdm_host")]
    extern "C" {
        fn read(location: *const u8, len: usize) -> isize;
        fn canonical(location: *const u8, len: usize) -> isize;
        fn var(name: *const u8, len: usize) -> isize;
        fn take(into: *mut u8);
        fn now_seconds() -> f64;
        fn implicit_timezone() -> i32;
        fn elapsed_ms() -> f64;
        fn panicked(message: *const u8, len: usize);
    }

    /// A panic's message handed to the page before the abort that follows
    /// it (a panic aborts on this target, as `unreachable', and std's
    /// stderr discards): the hook installed at the kernel's first question
    /// to its host, the hook it replaced run after it.
    pub fn report_panics() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let before = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
                let at = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
                let m = format!("panicked at {at}: {what}");
                unsafe { panicked(m.as_ptr(), m.len()) };
                before(info);
            }));
        });
    }

    fn staged(n: usize) -> Vec<u8> {
        let mut v = vec![0u8; n];
        unsafe { take(v.as_mut_ptr()) };
        v
    }

    fn answer(n: isize) -> Result<Vec<u8>, Option<String>> {
        if n >= 0 {
            Ok(staged(n as usize))
        } else if n == -1 {
            Err(None)
        } else {
            Err(Some(String::from_utf8_lossy(&staged((-n - 1) as usize)).into_owned()))
        }
    }

    pub struct JsHost;

    impl Host for JsHost {
        fn read(&self, location: &str) -> Result<Vec<u8>, String> {
            answer(unsafe { read(location.as_ptr(), location.len()) }).map_err(|m| m.unwrap_or_else(|| "the host gave no reason".to_string()))
        }

        fn canonical(&self, location: &str) -> Option<String> {
            answer(unsafe { canonical(location.as_ptr(), location.len()) }).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
        }

        fn now(&self) -> Now {
            Now { unix_seconds: unsafe { now_seconds() } as i64, implicit_timezone: unsafe { implicit_timezone() } as i16 }
        }

        fn elapsed(&self) -> Moment {
            Moment((unsafe { elapsed_ms() } * 1e6) as u64)
        }

        fn var(&self, name: &str) -> Option<String> {
            answer(unsafe { var(name.as_ptr(), name.len()) }).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
        }

        fn deep(&self, _name: &str, _bytes: usize, body: &mut (dyn FnMut(bool) + Send)) -> std::thread::Result<()> {
            body(false);
            Ok(())
        }

        fn descent_bound(&self) -> Option<usize> {
            Some(PAGE_DESCENT)
        }

        fn recursion_bound(&self) -> Option<usize> {
            Some(PAGE_RECURSION)
        }
    }
}
