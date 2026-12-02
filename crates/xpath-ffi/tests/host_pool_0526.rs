//! cl plan-0526 (decision 859; cl plan-0506 R3): the host guard is
//! ADMISSION RESERVATION as the CL engine's pool is (DOM's HOST-POOL,
//! RESERVE-EVALUATION, RELEASE-EVALUATION) — a pool the host sizes, each
//! evaluation reserving its memory ceiling before it starts and releasing
//! it after ([`XPath::evaluate_reserved`]); past the pool it is refused by
//! the HOST's condition, [`XPathError::Host`] `quota-host', retryable — not
//! XPDY0130, which is a limit the evaluation exceeded (XPath 3.1 §2.3.1),
//! and a busy host exceeded none. No allocator-level guard: the counting
//! allocator keeps each thread's count alone (NOGUARD). The cells mirror
//! cl plan-0506's POOL and plan-0471's CONCUR.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Barrier};
use std::time::Duration;
use xpath_ffi::{HostFunction, HostPool, Item, ItemSequence, Limits, Reservation, StaticContext, XPath, XPathError};

const MIB: u64 = 1 << 20;

fn ceiling(bytes: u64) -> Limits {
    Limits { memory_bytes: Some(bytes), ..Limits::default() }
}

fn compiled(text: &str) -> Arc<XPath> {
    XPath::compile(text.into(), StaticContext::new()).unwrap()
}

fn integer(r: &Result<Vec<Item>, XPathError>) -> Option<i64> {
    match r.as_ref().map(Vec::as_slice) {
        Ok([Item::Integer { value, .. }]) => Some(*value),
        _ => None,
    }
}

/// POOL (cl plan-0506's): 3 × 64 MiB grants three, then waits, then grants
/// after a release.
#[test]
fn pool_grants_three_then_waits_then_grants_after_a_release() {
    let pool = HostPool::new(3 * 64 * MIB);
    let mut answers: Vec<Reservation> = (0..4).map(|_| pool.reserve(64 * MIB, false)).collect();
    pool.release(64 * MIB);
    answers.push(pool.reserve(64 * MIB, false));
    assert_eq!(answers, [Reservation::Granted, Reservation::Granted, Reservation::Granted, Reservation::Wait, Reservation::Granted]);
    assert_eq!((pool.reserved(), pool.capacity()), (3 * 64 * MIB, 3 * 64 * MIB));
}

/// CONCUR (cl plan-0471's): four threads blocking on a pool of two
/// ceilings all finish, at most two holding at once.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "threads: WASI preview 1 has none (cl plan-0234, tools/green.sh wasm)")]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "threads: a page on wasm32-unknown-unknown has none (cl plan-0559, tools/green.sh js)")]
fn four_waiting_on_two_ceilings_run_at_most_two_at_once() {
    let pool = HostPool::new(2 * 64 * MIB);
    let (now, most) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
    let start = Arc::new(Barrier::new(4));
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let (pool, now, most, start) = (Arc::clone(&pool), Arc::clone(&now), Arc::clone(&most), Arc::clone(&start));
            std::thread::spawn(move || {
                start.wait();
                assert_eq!(pool.reserve(64 * MIB, true), Reservation::Granted);
                let n = now.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(n, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(50));
                now.fetch_sub(1, Ordering::SeqCst);
                pool.release(64 * MIB);
            })
        })
        .collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    assert_eq!((most.load(Ordering::SeqCst), pool.reserved()), (2, 0));
}

/// REFUSED: the door on a full pool is refused by the host's condition,
/// before the evaluation runs (`error()' would be FOER0000), the pool
/// unchanged.
#[test]
fn a_full_pool_refuses_quota_host_not_a_quota() {
    let pool = HostPool::new(64 * MIB);
    assert_eq!(pool.reserve(64 * MIB, false), Reservation::Granted);
    let r = compiled("error()").evaluate_reserved(None, Vec::new(), ceiling(16 * MIB), Arc::clone(&pool), false);
    match &r {
        Err(e @ XPathError::Host { message, retryable }) => {
            assert!(message.starts_with("quota-host: "), "{message}");
            assert!(*retryable);
            assert_eq!(e.code(), "");
            assert!(!message.contains("XPDY0130"), "{message}");
        }
        other => panic!("not the host's refusal: {other:?}"),
    }
    assert!(!matches!(r, Err(XPathError::Quota { .. })));
    assert_eq!(pool.reserved(), 64 * MIB);
}

/// RETRY: refused while the pool is full, the same door answers after a
/// release.
#[test]
fn the_refusal_is_retryable_after_a_release() {
    let pool = HostPool::new(64 * MIB);
    let x = compiled("count(1 to 1000)");
    assert_eq!(pool.reserve(48 * MIB, false), Reservation::Granted);
    assert!(matches!(x.evaluate_reserved(None, Vec::new(), ceiling(32 * MIB), Arc::clone(&pool), false), Err(XPathError::Host { .. })));
    pool.release(48 * MIB);
    assert_eq!(integer(&x.evaluate_reserved(None, Vec::new(), ceiling(32 * MIB), Arc::clone(&pool), false)), Some(1000));
}

/// RELEASED: whatever the evaluation answers — a value, a quota's
/// XPDY0130, a dynamic error — its reservation is released after.
#[test]
fn the_reservation_is_released_whatever_the_evaluation_answers() {
    let pool = HostPool::new(64 * MIB);
    let r = compiled("count(1 to 1000)").evaluate_reserved(None, Vec::new(), ceiling(16 * MIB), Arc::clone(&pool), false);
    assert_eq!((integer(&r), pool.reserved()), (Some(1000), 0));
    let steps = Limits { steps: Some(10), ..ceiling(16 * MIB) };
    let r = compiled("count(for $i in 1 to 1000 return $i)").evaluate_reserved(None, Vec::new(), steps, Arc::clone(&pool), false);
    assert!(matches!(&r, Err(XPathError::Quota { quota, .. }) if quota == "quota-steps"), "{r:?}");
    assert_eq!(pool.reserved(), 0);
    let r = compiled("error()").evaluate_reserved(None, Vec::new(), ceiling(16 * MIB), Arc::clone(&pool), false);
    assert_eq!((r.unwrap_err().code().to_string(), pool.reserved()), ("FOER0000".to_string(), 0));
}

/// The pool's reserved bytes, read by the host while an evaluation runs.
struct Reserved(Arc<HostPool>);
impl HostFunction for Reserved {
    fn call(&self, _: Vec<ItemSequence>) -> Result<Vec<Item>, XPathError> {
        Ok(vec![Item::Integer { value: self.0.reserved() as i64, type_name: String::new() }])
    }
}

/// CEILING: what the door reserves is the evaluation's memory ceiling,
/// held while it runs; with no ceiling it is refused by name, nothing
/// reserved.
#[test]
fn the_door_reserves_the_evaluations_ceiling() {
    let pool = HostPool::new(64 * MIB);
    let sc = StaticContext::new();
    sc.add_namespace("h".into(), "urn:host".into());
    sc.register_function("h:reserved".into(), 0, Arc::new(Reserved(Arc::clone(&pool)))).unwrap();
    let x = XPath::compile("h:reserved()".into(), sc).unwrap();
    let r = x.evaluate_reserved(None, Vec::new(), ceiling(16 * MIB), Arc::clone(&pool), false);
    assert_eq!((integer(&r), pool.reserved()), (Some(16 * MIB as i64), 0));
    let r = x.evaluate_reserved(None, Vec::new(), Limits::default(), Arc::clone(&pool), false);
    assert!(matches!(&r, Err(XPathError::Unsupported { message }) if message.contains("memory ceiling")), "{r:?}");
    assert_eq!(pool.reserved(), 0);
}

/// WAIT: told to wait, the door blocks until another thread releases,
/// then answers.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "threads: WASI preview 1 has none (cl plan-0234, tools/green.sh wasm)")]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "threads: a page on wasm32-unknown-unknown has none (cl plan-0559, tools/green.sh js)")]
fn told_to_wait_the_door_blocks_until_a_release() {
    let pool = HostPool::new(64 * MIB);
    assert_eq!(pool.reserve(64 * MIB, false), Reservation::Granted);
    let done = Arc::new(AtomicBool::new(false));
    let t = {
        let (pool, done) = (Arc::clone(&pool), Arc::clone(&done));
        std::thread::spawn(move || {
            let r = compiled("count(1 to 1000)").evaluate_reserved(None, Vec::new(), ceiling(32 * MIB), pool, true);
            done.store(true, Ordering::SeqCst);
            integer(&r)
        })
    };
    std::thread::sleep(Duration::from_millis(200));
    let before = done.load(Ordering::SeqCst);
    pool.release(64 * MIB);
    assert_eq!((before, t.join().unwrap(), pool.reserved()), (false, Some(1000), 0));
}

/// EXTERNAL: every name a host needs is xpath-ffi's public API (this file
/// is outside the crate), the pool shared as an Arc.
#[test]
fn every_name_is_the_hosts() {
    let pool: Arc<HostPool> = HostPool::new(MIB);
    let _: fn(&HostPool, u64, bool) -> Reservation = HostPool::reserve;
    let _: fn(&HostPool, u64) = HostPool::release;
    let _ = (pool.capacity(), pool.reserved(), Reservation::Wait);
    let _ = XPathError::Host { message: String::new(), retryable: true };
}

/// NOGUARD: no allocator-level guard — an armed evaluation beside a
/// thread holding 128 MiB answers, the other thread's bytes not its own.
#[test]
#[cfg_attr(target_os = "wasi", ignore = "threads: WASI preview 1 has none (cl plan-0234, tools/green.sh wasm)")]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "threads: a page on wasm32-unknown-unknown has none (cl plan-0559, tools/green.sh js)")]
fn no_allocator_level_guard() {
    let (held, go) = (Arc::new(Barrier::new(2)), Arc::new(Barrier::new(2)));
    let holder = {
        let (held, go) = (Arc::clone(&held), Arc::clone(&go));
        std::thread::spawn(move || {
            let block = std::hint::black_box(vec![1u8; 128 << 20]);
            held.wait();
            go.wait();
            block.len()
        })
    };
    held.wait();
    let r = compiled("count(1 to 1000)").evaluate_limited(None, Vec::new(), ceiling(16 * MIB));
    go.wait();
    assert_eq!((integer(&r), holder.join().unwrap()), (Some(1000), 128 << 20));
}
