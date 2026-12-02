//! The host's surface (cl plan-0304, mirroring cl plan-0303 and plan-0304's
//! CL side): what the host gives a FormModel at creation — the local time
//! zone (decision 460) and random()'s seed (decision 461) — what a host's
//! probe that fails gives it (decision 459), and what a model halted by a
//! fatal error answers every later operation (decision 495) — and, cl
//! plan-0317's decision 505, what it still serves: its probes, its scene
//! frames, and FormModel::halted, the host's reader of the halt. The oracle's
//! pins are XF1's (xforms/test/xf1-form-model.lisp); these are the same
//! properties, per runtime: the seed's VALUES are this generator's, not
//! SBCL's, so a seed is pinned by what it fixes, not by what it draws.
//! Decisions 458 and 494 (the feed's rebinding value and states) are the
//! replay's: scripts graph, x-09, x-10, x-11.

use std::path::PathBuf;
use weft_xforms::eval::XItem;
use weft_xforms::model::HostOptions;
use weft_xforms::scene::{scene_frame_text, SceneProducer};
use weft_xforms::targets::Verb;
use weft_xforms::{FormModel, Halt};

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/xforms")
}

fn read(path: &str) -> String {
    xdm::host::read_text(corpus().join(path)).unwrap()
}

/// The CL side's form text and IR of the replay script NAME.
fn form(name: &str) -> (String, String) {
    (read(&format!("cl/{name}.form.xml")), read(&format!("cl/{name}.ir.xml")))
}

fn make(name: &str, options: HostOptions) -> FormModel {
    let (source, ir) = form(name);
    FormModel::new_with(&source, &ir, options).unwrap_or_else(|(h, _)| panic!("{name}: {h:?}"))
}

/// A form with a control (title, on d:item[1]/@v), a trigger deleting the
/// first item (del), a trigger whose insert's nodeset fails (bad).
const FORM: &str = "x-11-rebind-same-states";

fn string(fm: &FormModel, expr: &str) -> String {
    fm.form_model_string(expr).unwrap()
}

fn draws(fm: &FormModel, n: usize) -> Vec<f64> {
    (0..n)
        .map(|_| match fm.form_model_eval("random()").unwrap().first() {
            Some(XItem::Atom(xdm::AtomicValue::Double(x))) => *x,
            other => panic!("random() gave {other:?}"),
        })
        .collect()
}

fn seeded(seed: u64) -> FormModel {
    make(FORM, HostOptions { random_seed: Some(seed), ..HostOptions::default() })
}

// ------------------------------------------------------------ 460: the zone

#[test]
fn decision_460_local_is_utc_when_the_host_gives_no_zone() {
    let fm = make(FORM, HostOptions::default());
    assert_eq!(&string(&fm, "local-dateTime()")[19..], "Z");
    assert_eq!(&string(&fm, "local-date()")[10..], "Z");
    assert_eq!(string(&fm, "adjust-dateTime-to-timezone('2026-01-01T00:00:00Z')"), "2026-01-01T00:00:00Z");
}

#[test]
fn decision_460_local_is_the_zone_the_host_gives_at_creation() {
    let mut got = Vec::new();
    for tz in [600, -330] {
        let fm = make(FORM, HostOptions { timezone_minutes: tz, ..HostOptions::default() });
        got.push(string(&fm, "local-dateTime()")[19..].to_string());
        got.push(string(&fm, "adjust-dateTime-to-timezone('2026-01-01T00:00:00Z')"));
    }
    assert_eq!(got, ["+10:00", "2026-01-01T10:00:00+10:00", "-05:30", "2025-12-31T18:30:00-05:30"]);
}

#[test]
fn decision_460_a_zone_beyond_14_hours_is_refused_at_creation() {
    let (source, ir) = form(FORM);
    for tz in [841, -841] {
        match FormModel::new_with(&source, &ir, HostOptions { timezone_minutes: tz, ..HostOptions::default() }) {
            Err((Halt::Error(m), None)) => assert!(m.contains("is not a time zone"), "{m}"),
            Err((h, _)) => panic!("{tz}: {h:?}"),
            Ok(_) => panic!("{tz}: made"),
        }
    }
    assert!(FormModel::new_with(&source, &ir, HostOptions { timezone_minutes: 840, ..HostOptions::default() }).is_ok());
}

// ------------------------------------------------------------ 461: the seed

#[test]
fn decision_461_one_seed_one_sequence_in_0_1_another_seed_another() {
    let (a, b, c) = (draws(&seeded(42), 3), draws(&seeded(42), 3), draws(&seeded(43), 3));
    assert_eq!(a, b);
    assert!(a.iter().all(|x| (0.0..1.0).contains(x)), "{a:?}");
    assert_ne!(a, c);
}

#[test]
fn decision_461_the_generator_is_the_forms_and_random_true_is_reproducible_under_a_seed() {
    let a = seeded(42);
    draws(&seeded(42), 2);
    assert_eq!(draws(&a, 3), draws(&seeded(42), 3), "another model's draws do not move this one's");
    let run = || {
        let m = seeded(7);
        ["random()", "random(true())", "random()"].map(|e| string(&m, e))
    };
    assert_eq!(run(), run());
}

#[test]
fn decision_461_without_a_seed_the_host_entropy_seeds_each_model() {
    let (source, ir) = form(FORM);
    let new = || FormModel::new(&source, &ir).unwrap_or_else(|(h, _)| panic!("{h:?}"));
    let (a, b) = (new(), new());
    assert_ne!(draws(&a, 2), draws(&b, 2), "two unseeded models drew the same sequence: no entropy");
}

// ------------------------------------------------------------ 459: a probe

#[test]
fn decision_459_a_failing_probe_is_the_hosts_error_and_the_form_runs_on() {
    let fm = make(FORM, HostOptions::default());
    let events = fm.st.borrow().trace.len();
    match fm.form_model_eval("digest('abc', 'MD4')") {
        Err(Halt::Probe { expr, .. }) => assert_eq!(expr, "digest('abc', 'MD4')"),
        other => panic!("{:?}", other.map(|v| v.len())),
    }
    assert!(matches!(fm.form_model_string("digest('abc', 'MD4')"), Err(Halt::Probe { .. })));
    assert_eq!(fm.st.borrow().trace.len(), events, "nothing dispatched into the form");
    assert!(fm.controller_action(Verb::SetValue("zz"), "title").unwrap());
    assert_eq!(fm.st.borrow().revision, 1, "the next write is published");
    assert_eq!(string(&fm, "d:item[1]/@v"), "zz");
}

// ------------------------------------------------------------ 495: the halt

/// Every host operation on FM: set-value, activate, dispatch, set-index,
/// perform — each Ok or the halt it met.
fn every_operation(fm: &FormModel) -> Vec<Result<(), Halt>> {
    vec![
        fm.controller_action(Verb::SetValue("zz"), "title").map(|_| ()),
        fm.controller_action(Verb::Activate, "del").map(|_| ()),
        fm.form_model_dispatch("xforms-recalculate", Some("m")).map(|_| ()),
        fm.run_operation(|_| Ok(())),
        fm.with_perform(|fm| {
            let n = fm.form_model_eval("d:item[1]/@v")?.into_iter().find_map(|i| if let XItem::Node(n) = i { Some(n) } else { None }).unwrap();
            fm.write_value(n, "w").map(|_| ())
        }),
    ]
}

fn assert_refuses_everything(fm: &FormModel, event: &str) {
    let (events, batches, revision) = { let st = fm.st.borrow(); (st.trace.len(), st.batches.len(), st.revision) };
    for r in every_operation(fm) {
        assert_eq!(r, Err(Halt::Halted { event: event.into() }));
    }
    let st = fm.st.borrow();
    assert_eq!((st.trace.len(), st.batches.len(), st.revision), (events, batches, revision), "nothing dispatched or published");
    drop(st);
    assert_eq!(fm.halted().as_deref(), Some(event), "the host's reader names the halt");
    assert_eq!(string(fm, "d:item[1]/@v"), "a", "a probe still reads the halted model");
}

#[test]
fn decision_495_a_hosts_dispatch_of_an_exception_halts_the_model() {
    let fm = make(FORM, HostOptions::default());
    assert!(matches!(fm.form_model_dispatch("xforms-compute-exception", Some("m")), Err(Halt::Fatal { ref event, .. }) if event == "xforms-compute-exception"));
    assert_refuses_everything(&fm, "xforms-compute-exception");
}

#[test]
fn decision_495_an_actions_binding_exception_halts_the_model() {
    let fm = make(FORM, HostOptions::default());
    assert!(matches!(fm.controller_action(Verb::Activate, "bad"), Err(Halt::Fatal { ref event, .. }) if event == "xforms-binding-exception"));
    assert_refuses_everything(&fm, "xforms-binding-exception");
}

#[test]
fn decision_495_the_model_a_halted_initialization_hands_the_host_refuses_too() {
    let (source, ir) = form("x-14-halt-init");
    match FormModel::new(&source, &ir) {
        Err((Halt::Fatal { event, .. }, Some(fm))) => {
            assert_eq!(event, "xforms-binding-exception");
            assert_refuses_everything(&fm, "xforms-binding-exception");
            assert_eq!(fm.st.borrow().revision, 0);
        }
        Err((h, _)) => panic!("{h:?}"),
        Ok(_) => panic!("initialized"),
    }
}

#[test]
fn decision_495_no_fatal_error_no_halt_and_a_probes_failure_halts_nothing() {
    let fm = make(FORM, HostOptions::default());
    assert!(fm.form_model_eval("digest('abc', 'MD4')").is_err());
    assert_eq!(fm.halted(), None);
    assert!(every_operation(&fm).iter().all(Result::is_ok));
    assert_eq!(fm.st.borrow().revision, 3, "three published: the set-value, the delete, the perform (a recalculate and an empty operation change nothing)");
}

// ------------------------------------------------------------ 505: reads after a halt

/// FM past its first frame, then HALT, then what decision 505 says a halted
/// model still serves: the reader, a probe, the next frame (produced, empty:
/// nothing was published), the scene as it stood; then a write refused and
/// the frame after it, empty (cl XF1-HALTED-READS).
fn assert_serves_reads_and_frames(fm: &FormModel, halt: impl FnOnce(&FormModel) -> Result<(), Halt>, event: &str) {
    let (mut producer, _) = SceneProducer::first_frame(fm).unwrap();
    let scene = fm.form_scene().unwrap();
    assert!(matches!(halt(fm), Err(Halt::Fatal { event: ref e, .. }) if e == event));
    assert_eq!(fm.halted().as_deref(), Some(event));
    assert_eq!(string(fm, "d:item[1]/@v"), "a");
    assert_eq!(string(fm, "count(d:item)"), "2");
    assert_eq!(producer.next_frame(fm).unwrap(), scene_frame_text(1, &[], false), "the next frame, empty");
    assert_eq!(fm.form_scene().unwrap(), scene, "the scene as it stood");
    assert_eq!(fm.controller_action(Verb::SetValue("zz"), "title").map(|_| ()), Err(Halt::Halted { event: event.into() }));
    assert_eq!(producer.next_frame(fm).unwrap(), scene_frame_text(2, &[], false), "the frame after a refused write, empty");
}

#[test]
fn decision_505_after_a_hosts_dispatch_a_halted_model_serves_reads_and_frames() {
    let fm = make(FORM, HostOptions::default());
    assert_serves_reads_and_frames(&fm, |fm| fm.form_model_dispatch("xforms-compute-exception", Some("m")).map(|_| ()), "xforms-compute-exception");
}

#[test]
fn decision_505_after_an_actions_binding_exception_likewise() {
    let fm = make(FORM, HostOptions::default());
    assert_serves_reads_and_frames(&fm, |fm| fm.controller_action(Verb::Activate, "bad").map(|_| ()), "xforms-binding-exception");
}

#[test]
fn decision_505_the_model_a_halted_initialization_hands_the_host_reads_its_halt_and_produces_frames() {
    let (source, ir) = form("x-14-halt-init");
    let Err((_, Some(fm))) = FormModel::new(&source, &ir) else { panic!("x-14 did not halt at initialization") };
    assert_eq!(fm.halted().as_deref(), Some("xforms-binding-exception"));
    let (mut producer, first) = SceneProducer::first_frame(&fm).unwrap();
    assert!(first.starts_with("<frame "), "{first}");
    assert_eq!(producer.next_frame(&fm).unwrap(), scene_frame_text(1, &[], false));
}

#[test]
fn decision_505_a_running_model_is_not_halted_and_a_probes_failure_leaves_it_so() {
    let fm = make(FORM, HostOptions::default());
    assert_eq!(fm.halted(), None);
    assert!(matches!(fm.form_model_eval("digest('abc', 'MD4')"), Err(Halt::Probe { .. })));
    assert_eq!(fm.halted(), None);
}

// ------------------------------------------------------------ 527: the halting operation closes its batch

/// cl XF1's and XF3's decision 527 cells: an action that writes and then
/// fails fatally publishes its write as the next revision, its next frame
/// shows exactly that write, and then the model halts, publishing nothing.
#[test]
fn decision_527_an_action_that_writes_then_fails_publishes_its_write_and_its_frame_agrees() {
    let fm = make("x-17-halt-mid-write", HostOptions::default());
    let (mut producer, _) = SceneProducer::first_frame(&fm).unwrap();
    assert!(matches!(fm.controller_action(Verb::Activate, "bad"), Err(Halt::Fatal { ref event, .. }) if event == "xforms-binding-exception"));
    let changes = fm.changes();
    assert_eq!(changes.len(), 1, "the halting operation's batch");
    assert_eq!(changes[0].revision, 1);
    assert_eq!(changes[0].values.iter().map(|(_, n)| fm.store.string_value(*n)).collect::<Vec<_>>(), vec!["w".to_string()]);
    assert_eq!(
        producer.next_frame(&fm).unwrap(),
        r#"<frame xmlns="http://afluentlife.com/ns/ui-scene" xmlns:s="http://afluentlife.com/ns/ui-scene" xmlns:svg="http://www.w3.org/2000/svg" revision="1"><content id="title~t">w</content></frame>"#,
        "the next frame shows exactly the write the feed announced"
    );
    assert_eq!(fm.halted().as_deref(), Some("xforms-binding-exception"));
    assert_eq!(fm.controller_action(Verb::SetValue("zz"), "title").map(|_| ()), Err(Halt::Halted { event: "xforms-binding-exception".into() }));
    assert_eq!(fm.changes().len(), 1, "nothing published after the halt");
}

#[test]
fn decision_527_a_halting_operation_that_wrote_nothing_publishes_nothing() {
    let fm = make(FORM, HostOptions::default());
    assert!(matches!(fm.controller_action(Verb::Activate, "bad"), Err(Halt::Fatal { .. })));
    assert!(fm.changes().is_empty());
    assert_eq!(fm.st.borrow().revision, 0);
}

// ------------------------------------------------------------ 546: the halting batch, in the handler's order

/// The values a batch carries, as their nodes' strings.
fn batch_values(fm: &FormModel) -> Vec<(u64, Vec<String>)> {
    fm.changes().iter().map(|b| (b.revision, b.values.iter().map(|(_, n)| fm.store.string_value(*n)).collect())).collect()
}

/// cl XF1's and XF3's decision 546 cells, the host OUTSIDE the operation
/// (a HANDLER-CASE or a HANDLER-BIND in CL): a Rust fatal is the Err a
/// public operation returns, so the host meets it after run_operation has
/// marked the halt and closed the batch — the order CL's handler now gives
/// both shapes — and the frame it takes then shows exactly that write.
#[test]
fn decision_546_a_host_meets_the_fatal_with_the_halting_batch_already_published() {
    let fm = make("x-17-halt-mid-write", HostOptions::default());
    let (mut producer, _) = SceneProducer::first_frame(&fm).unwrap();
    let r = fm.controller_action(Verb::Activate, "bad");
    let at_the_err = (batch_values(&fm), fm.st.borrow().revision, fm.halted());
    assert!(matches!(r, Err(Halt::Fatal { ref event, .. }) if event == "xforms-binding-exception"));
    assert_eq!(at_the_err, (vec![(1, vec!["w".to_string()])], 1, Some("xforms-binding-exception".to_string())));
    assert_eq!(
        producer.next_frame(&fm).unwrap(),
        r#"<frame xmlns="http://afluentlife.com/ns/ui-scene" xmlns:s="http://afluentlife.com/ns/ui-scene" xmlns:svg="http://www.w3.org/2000/svg" revision="1"><content id="title~t">w</content></frame>"#
    );
}

/// cl XF3's decision 546 inner cells: code INSIDE the operation — a
/// with_perform body receiving the Err of the raw dispatch of the failing
/// trigger's DOMActivate, CL's handler inside a WITH-PERFORM body — meets it
/// before the operation's close: nothing published, no halt. Propagated,
/// the batch and the halt are there; swallowed, as by CL's inner
/// HANDLER-CASE, the model never halts and the write is published as an
/// ordinary batch.
#[test]
fn decision_546_code_inside_the_operation_meets_the_fatal_before_the_close() {
    for swallow in [false, true] {
        let fm = make("x-17-halt-mid-write", HostOptions::default());
        let (e, rctx) = fm.resolve_id(Some("bad"), &Vec::new()).unwrap().unwrap();
        let mut inner = None;
        let r = fm.with_perform(|fm| match fm.dispatch("DOMActivate", e, rctx) {
            Err(h) => {
                inner = Some((batch_values(fm), fm.st.borrow().revision, fm.halted()));
                if swallow { Ok(()) } else { Err(h) }
            }
            Ok(_) => Ok(()),
        });
        assert_eq!(inner, Some((vec![], 0, None)), "inside the operation, before its close (swallow {swallow})");
        assert_eq!(batch_values(&fm), vec![(1, vec!["w".to_string()])], "the write published (swallow {swallow})");
        if swallow {
            assert!(r.is_ok());
            assert_eq!(fm.halted(), None, "a swallowed fatal never reaches run_operation: no halt");
        } else {
            assert!(matches!(r, Err(Halt::Fatal { ref event, .. }) if event == "xforms-binding-exception"));
            assert_eq!(fm.halted().as_deref(), Some("xforms-binding-exception"));
        }
    }
}
