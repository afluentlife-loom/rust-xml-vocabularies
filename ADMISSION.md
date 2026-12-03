# Admission — what this port carries

David's decision 621 (cl plan-0374, 2026-11-18): a port carries only what a
named host scenario needs. Everything else is a **named refusal** — one
cause name — not "not yet".

## The host scenarios

1. **The XForms / SVG scene runtime** — `crates/xforms` (the FormModel over
   the compiled-form IR, the change feed, the scene frames) and
   `crates/svg-syntax`, on `xdm`, `xdm-generated`, `xpath-parse` and
   `xpath-ir` (decision 402: Rust is the ship runtime for the scene
   pipeline, whose forms' expressions are read when the form runs).
2. **Host XPath** — `crates/xpath-ffi` over `xpath-parse` and `xpath-ir`:
   compile an XPath 3.1 (or, on request, 4.0) expression, evaluate it over
   parsed documents, typed results and W3C error codes (plan-0213, cl
   plan-0336). Its HOST GUARD is admission reservation, as the CL engine's
   pool is (cl plan-0526, decision 859): a `HostPool` the host sizes,
   `XPath::evaluate_reserved` reserving the evaluation's memory ceiling
   before it starts and releasing it after, no room refused
   `XPathError::Host` (`quota-host', retryable, no XPDY0130) — and no
   allocator-level guard: the counting allocator counts each thread alone.
3. **Host XSLT** (cl plan-0601, decision 1014) — a host loads a stylesheet
   at run time and transforms with it: `crates/xpath-ir/src/xslt/` (the
   run-time compiler, route A: `compile_text`, `compile_text_with` for
   static parameters, `transform::run`), and `fn:transform` from host
   XPath and XQuery through it. Behind the `xslt` feature of `xpath-ir`,
   `xpath-parse`, `xforms` and `xpath-ffi`, in no crate's default (the
   device builds stay without it).
4. **XPointer in a page** (cl plan-0709, decision 1208) — precise
   addressing on pages a host serves: `crates/xpointer` (the XPointer
   Framework's shorthand and scheme chain, element() and xmlns(), and the
   xpointer() scheme on xpath-parse and xpath-ir's XPath 3.1), its page
   module `examples/xpointer_page.rs` (wasm32-unknown-unknown) behind
   `js/xpointer.mjs`, a fragment identifier (`js/xpointer-fragment.mjs`) and
   an htmx extension (`js/htmx-xpointer.mjs`). Held to the CL module by its
   cells (tests/conformance_0709.rs) and in the js tier by
   js/xpointer-test.mjs. Not here, as the CL module defers them: the 2002
   draft's ranges and here() / origin().

What those need is in the green tiers (`tools/green.sh`, `tools/green.sh
wasm`, `tools/green.sh js`; each tier runs `--features xslt` beside the
default and no features since cl plan-0601). The kernel crates, the XQuery 3.1 reader and its parity with the CL
reader (`xquery-parser`, `xpath-ir`'s xquery_parity and xquery_cases), and
the compiled-stylesheet host (`xslt-runner`, `crates/stylesheets/catalog`)
stay where they are: the scene runtime and host XPath are built on them.

## Parked: the code stays, out of the green tiers and the ratchets

| cause name | what | where it is | how to build it |
|---|---|---|---|
| `xquery-40-parity` | the XQuery reader and evaluator under 4.0 held to the qt4 corpus or the CL oracle, beyond what the scene / XForms runtime needs (it reads XPath, not XQuery) | test targets behind the `parked` feature: `xpath-ir`'s xquery_qt4_reads_40, xquery_40_grammar_0353, xquf_0368, generation_0368, expath_binary_0353; `xquery-parser`'s raw_40_0355, axes_40_0347, for_over_0366; and the qt4 / qt4-as-31 bands of `examples/xquery` | `--features parked` |
| `aot-parity` | the W3C XSLT 3.0 suite compiled to Rust by the CL image's printer and compared with the engine (route B). STAYS PARKED (cl plan-0592 R2, decision 1015): it is a second front end (CL's compiler) beside route A's, with SBCL in every user's build, and its measured speed over route A is small (cl plan-0592 F3, F4). A future SPEED TIER is route A's OWN compiler run at build time — a build step taking a stylesheet to a module with the same transform signature, first emitting A's compiled plan, later Rust generated from it where a measured transform gap pays — one semantics by construction, its ratchet an A/B DIFFERENTIAL (a ceiling on the cases A and the build-time tier answer differently, never raised) | `crates/stylesheets/xslt30*`, `tools/ratchet.sh`, `docs/ratchet.md`, `docs/destination.md` | `tools/green.sh aot` refuses by this name; `tools/ratchet.sh` still runs and books |
| `xquf-eval` | what is left of the XQuery Update Facility's EVALUATOR's cause since every form is evaluated (un-parked below: replace value of node, cl plan-0517; copy modify and transform with, cl plan-0534; every other form, cl plan-0573): an updating expression evaluated outside an updating evaluation, and an `xquf-` IR head no reader writes, are not yet by this one cause (src/plan.rs XQUF_EVAL, its pin xquf_0368 behind `parked`); beside it, the update export's RATCHET RUNS — the 15 MB export (cl plan-0443) stays out of the tree, read from $QT4_XQUF_CASES and skipped without it, its floor raised and never lowered — and host XPath's security cells. The RECEIVER is not parked (cl plan-0457, decision 731; below) | src/plan.rs's XQUF_EVAL; test targets `xforms`'s pul_export_0443, xquf_replace_value_0517, xquf_copy_modify_0534 and xquf_remaining_0573 and `xpath-ffi`'s remote_xpath_0433 — the `xquf` feature of `xforms` and `xpath-ffi`, in no default | `--features xquf` |

A parked surface is not maintained against the engine: a change there is not
owed, and a red there is not a red of this port. Un-parking one is a decision,
with its host scenario named.

## Un-parked: the run-time XSLT compiler (cl plan-0601, decision 1014)

Route A — XSLT read and compiled at run time (`crates/xpath-ir/src/xslt/`)
and `fn:transform` through it — is the port's user-facing XSLT tier, for
host scenario 3 (host XSLT) and for `fn:transform` from host XPath and
XQuery. Since cl plan-0374 (decision 621) it was parked as
`xslt-runtime-compiler`; cl plan-0592 measured it green at the tip and
past Swift's level, and cl plan-0601 un-parked it:

- **In every tier.** `tools/green.sh`, `wasm` and `js` each run a third
  feature set, `--features xslt`: the compiler's tests, cl plan-0600's
  allocation ratchet over its hot paths (`xpath-ir`'s
  tests/hot_paths_xslt_0600.rs, and cl plan-0630's over positional
  patterns and steps, tests/positional_patterns_0630.rs) and cl plan-0601's cells
  (tests/xslt_entry_0601.rs: XSLT 3.0 §2.3.4's default entry, static
  parameters by their types) — natively, on wasm32-wasip1 and on
  wasm32-unknown-unknown in node (measured green by cl plan-0601, the risk
  cl plan-0592 named).
- **Held to the CL engine by a ratchet.** `tools/xslt-ratchet.sh` runs the
  compiler over the W3C XSLT 3.0 suite against two oracles kept out of the
  tree and pinned in docs/frozen-inputs.tsv — the CL engine's answers
  (`$XSLT_ENGINE_ANSWERS`, tools/xslt-engine-answers.lisp in a CL image:
  each case as CL's xslt30 driver runs it, parameters, initial mode and
  xsl:evaluate included) and Swift's export (`$XSLT_SWIFT_EXPORT`), both
  archived in the CL project's table store, which the script fetches an
  oracle from when it is not given (tools/frozen-fetch.py, cl plan-0718),
  both re-pinned by cl plan-0720 to bytes that can be remade (the CL
  answers from any suite root; the Swift export without unicode-90,
  56,124 bytes short of the old pin for a cause not found); every pinned
  external input archived or its reason stated (`--check`) — its
  SAME, agreement and CL passes agreed per feature area held to
  docs/xslt-ratchet.tsv's floors, raised by `--book` and never lowered. At
  cl plan-0601: 9,036 of CL's 11,271 passes agreed, 8,087 byte-identical
  of 11,078 cases; 3,807 byte-identical over Swift's export.
- **A recursion is refused, never the host aborted** (cl plan-0627,
  decision 1057; cl plan-0619 F7). Every door a recursion without end
  passes — a template's body, the built-in rule, an xsl:function or XQuery
  declared function, a function item — enters the evaluation's
  `ctx::Recursion`, and the next level is refused `err:XPDY0130` (XPath 3.1
  §2.3.1, the CL engine's code for the same limit, cl plan-0596), a dynamic
  error xsl:try and try/catch catch: `recursion-stack` natively, under
  256 KB of the thread's own stack left (its bounds read from pthread on
  macOS, iOS, Linux and Android); `recursion-depth` on wasm32, at
  `xdm::host::PAGE_RECURSION` (350 calls), since the engine's own stack is
  unreadable there; or at the bound a host sets
  (`Host::recursion_bound`, libxslt's xsltMaxDepth's place). Held by
  tests/recursion_bound_0627.rs in every tier: xsltmark dbtail at 10,000
  and 100,000 rows refused by name, the process alive.
- **The tree walkers over a deep source** (cl plan-0637, decision 1074;
  cl plan-0627 R2). The kernel's walks over a tree keep their pending work
  on a worklist (`xdm::pending::Pending`, its first 32 frames in place), not
  the control stack, making the recursion's visits in its order: the
  descendant axis (`NodeRef::descendants`, `any_descendant`, xpath-ir's
  descendant step), a node's string value, the copies (`rt::copy_node`, the
  strip's, copy-namespaces="no", fn:parse-xml-fragment's, fn:serialize's),
  the serializer (`write_node`, its namespace scope searched by the frames
  that declare), fn:deep-equal (pairs in lockstep), the accumulators' walk
  and fn:xml-to-json. A source nested 1,000,000 deep, which aborted the
  process natively at 12,413-104,336 levels and trapped on a page, is
  walked in every tier. Held by tests/tree_walkers_0637.rs.
- **The small browser gaps** (cl plan-0628, decisions 1058, 1062, 1064;
  cl plan-0619 F3). In route A by default, as the CL engine answers:
  exsl:node-set of EXSLT common (the one EXSLT function; decision 1064),
  disable-output-escaping (XSLT 3.0 §26.2: a text node's characters carry
  the property in final output state, the serializer writes them as they
  are), XSLT 3.0 §26's default output method when no xsl:output names one (the
  oracle's runner, examples/xslt.rs, serializes by the declared method as
  CL's answers do), xsl:sort's case-order and lang with no collation
  (XSLT 3.0 §13.1.3: the UCA, the engine's choice), and XSLT 3.0 §21.4's XTDE3365
  for a map constructor's duplicate key in a 3.0 stylesheet (XQDY0137
  elsewhere). Behind THE BROWSER PROFILE (`xslt::State::browser_profile`,
  off unless the host turns it on, as the engine's
  FN::*DOCUMENT-FAILURES-IGNORED* is): document() of a resource that
  cannot be had gives no node (XSLT 3.0 §20.1's recovery, libxslt's answer); the
  html method's href, action, src and a/@name escaped as libxslt escapes
  them; an xsl:sort with no collation and no default-collation in scope
  compared as Blink and WebKit do (ICU "en", tertiary, upper case first
  unless case-order="lower-first"). Held by tests/browser_gaps_0628.rs
  (64 cells, CL's or the profile's answer each) and xpath-ffi
  tests/map_code_0628.rs in every tier.
- **Not claimed.** Schema-aware processing (XSLT 3.0 §27.2: an imported
  schema, a validated source): is-schema-aware answers `no`,
  xsl:import-schema is refused `XTSE1650` and what asks for validation or a
  typed node `XTSE1660` (cl plan-0715, decision 1223;
  `crates/xpath-ir/tests/not_schema_aware_0715.rs`). Nor packages
  (xsl:use-package, refused not yet by name), and what the ratchet's
  oracle does not yet ask (several stylesheets, an initial function, an
  initial match selection): each counted by its reason, never a pass.

## Un-parked: replace value of node, the Selvedge slice (cl plan-0517, decision 849)

For a host editing a live document through one updating form (cl plan-0477
F5; Swift's slice, cl plan-0491): `replace value of node L with E` (XQUF
3.0 §5.3.2) is read as the CL engine's IR, its category rules checked
(`xquery-parser`'s categories.rs: XQUF 3.0 §7, XUST0001), and evaluated
into a pending update list in the receiver's own form (`xpath-ir`'s
src/update.rs: each target addressed from its xdm node, the bridge) that
the receiver applies all or nothing — every base checked against the state
the list was computed against, every address and XUDY0017 before any edit
(XQUF 3.0 §8.2.1) — after which a Document is built back from each edited
tree for every later read. THE TWO CALLS (decision 795): `XQueryUpdate` is
read once with the external variables its host declares and evaluated with
their values — never interpolated into its text — to a `PendingUpdateList`,
nothing edited; `apply` is the second call; `replacing_value(location)`'s
value is always `$value`. A target in no live document is refused by name,
`xquf-target-not-live`. UNTYPED ONLY (decision 796): upd:removeType and
upd:setToUntyped change nothing on an untyped tree, and xml:id is an ID by
its name. In every tier, held by `xpath-ir`'s xquf_replace_value_0517 and
`xquery-parser`'s xqueryx_0517 (the reader's IR written as XQueryX, XQUF
3.0 Appendix E.1); the export's replace-value rows are held to CL — verdict,
each list byte for byte, each after-document, each text's XQueryX — by
`xforms`'s xquf_replace_value_0517, behind `xquf`, its floors (cl
plan-0534, decision 876) reddening a retreat into refusal.

## Un-parked: copy modify and transform with (cl plan-0534, decision 877)

XQUF 3.0 §5.6's copy modify and XQUF 3.0 §5.7's transform with (XQuery
4.0's TransformWithExpr alike) are read as the CL reader writes them and
evaluated on the same list and receiver (`crates/xpath-ir/src/update.rs`
copy, copy_modify): each copy clause's source one node or XUTY0013, copied
PARENTLESS into the evaluation's arena with a new identity (its namespaces
as copy-namespaces says); the modify clause evaluated to its OWN list,
XUDY0014 for a target no copy holds; that list written over the bridge (its
bases the copies' carried trees) and applied by the receiver all or
nothing; each edited copy built back from its tree for the return. A try
clause checks its own primitives for XUDY0017 before it returns them (XQUF
3.0 §7.5). The forms they hold are read, or refused by name, as anywhere
else. In every tier, held by `xpath-ir`'s xquf_copy_modify_0534; the
export's copy-modify rows held to CL, list by list and after-document by
after-document, by `xforms`'s xquf_copy_modify_0534, behind `xquf`, with
its floors.

## Un-parked: every other updating form (cl plan-0573, decision 959)

XQUF 3.0 §5.1's insert (every position, attributes included), §5.2's
delete, §5.3.1's replace node, §5.4's rename, §5.5's invoke updating and
the updating functions (§2.3: %updating declarations, their static calls,
a dynamic call of one XUDY0038, XQUF 3.0 §7.11), and §6.1's fn:put are read
as the CL reader writes them and evaluated on the same list and receiver
(`crates/xpath-ir/src/update.rs`): the insertion sequence an element
constructor's content (an element constructed under `construction
preserve' annotated xs:anyType, `xdm`'s one element annotation), each
form's dynamic errors in CL's order, upd:compatibilityCheck where a try or
a modify clause checks its own list. A put goes to the HOST'S WRITER
(`xdm::host::Writer`, plan-0559's interface gaining a hook): with none it is
refused by name, `xquf-put-ungranted`; one it does not admit is FODC0016.
The revalidation declaration (XQUF 3.0 §4.1) is read; a strict or lax list
is written in its mode and owed to CL (refused `xquf-owed-unreceived` on the
device, cl plan-0529). In every tier, held by `xpath-ir`'s
xquf_remaining_0573; the export's updating rows held to CL — verdict, list
byte for byte, after-document, XQueryX (a no-standard-spelling text refused
with CL's reason) — by `xforms`'s xquf_remaining_0573, behind `xquf`, with
its floors.

## Un-parked: the pending update list's receiver (cl plan-0457, decision 731)

For the scene runtime (scenario 1) receiving an update the CL engine
computed (cl plan-0433's sync design): `crates/xpath-ir/src/pul.rs` decodes
a pending update list, checks it and applies it to the device's own copy of
its base — XQUF 3.0 §8.1's twelve primitives over typed trees, XQUF 3.0
§8.2.3's checks its own, all or nothing (cl plan-0444). It is in every tier
(`tools/green.sh`, `tools/green.sh wasm`), held by its own cells: `xforms`'s
pul_0433, pul_receiver_0444, quota_0445, pul_modes_0500, pul_owed_0522 and pul_unreceived_0529. Since cl plan-0457 (decision
731), out of the `xquf-design` row, which became `xquf-eval` above.

THE DEVICE CONTRACT — what a host receiving a list may rely on, each clause
held by pul_receiver_0444's the_device_contract:

- **Storage is granted, never a default** (cl plan-0433 F3). `apply`, and
  `apply_granted` with no grant, refuse a list holding a put before its
  first edit, `xquf-put-ungranted`; a grant is the host's function of a URI,
  a put it does not admit FODC0016 with the trees as they were, and an
  admitted put comes back staged for the host to write once the whole list
  has applied. Host XPath grants none: fn:put there is refused by the same
  cause (src/plan.rs XQUF_PUT_UNGRANTED).
- **An attribute named xml:id is an ID by its name** (cl plan-0456,
  decision 732; XDM 3.1: `The is-id property is always true for attributes
  named xml:id'): from a parse with no DTD, under an insertion's
  setToUntyped, renamed to xml:id, its value replaced — as the CL engine's
  one judgment answers (cl plan-0457).
- **A rename keeps the bindings the element held** (cl plan-0456, decision
  733; XQUF 3.0 §8.1.11): a carried copy as a parse, the new name's binding
  added.
- **Revalidation is CL's** (cl plan-0500, decision 813; XQUF 3.0 §3.1,
  §8.2.4): `apply_in_mode` is handed the mode the host was told the list
  was applied in, refuses a list of another mode, or of none of skip,
  strict and lax, before its first edit, and applies a strict or lax list
  WITHOUT revalidating it — the after-document carries upd:removeType's
  annotations, and `Applied::owed` names each base holding a node marked
  for revalidation, for the host to have revalidated by CL. `apply_in_mode`
  is the door of a host holding a channel to CL; the device's doors are
  below. Held by pul_modes_0500.
- **What is owed is handed to CL** (cl plan-0522, decision 853; XQUF 3.0
  §8.2.3, §8.2.4): `owed_form` writes the mode and each owed base's tree
  as the list left it (`xquf-owed` version 1); CL revalidates them through
  the engine's own upd:revalidate against the schemas its host holds (the
  export carries none, decision 861) and answers `xquf-revalidated`
  version 1; `receive_revalidated` takes the revalidated trees into the
  owed bases, or on CL's error puts the roots back as they were before the
  list and raises its code. The receiver itself still does not revalidate.
  Held by pul_owed_0522.
- **A strict or lax list is not received on the device** (cl plan-0529,
  decision 865; XQUF 3.0 §8.2.4): the device has no channel to CL, so what
  such a list owes revalidation cannot be had done. Its doors (`apply`,
  `apply_granted`, `apply_limited`) refuse a list whose own mode is strict
  or lax by name, `xquf-owed-unreceived`, after the host's quota and before
  its digests are read or anything is edited — until the scene runtime's
  sync carries `owed_form` and CL's answer. No channel is built: the
  harness's round trip through CL (`apply_in_mode`, `owed_form`,
  `receive_revalidated`, pul_export_0443) stays the oracle path. Held by
  pul_unreceived_0529.

## Open: the in-scope prefixes over a deep tree (cl plan-0637, plan-0666)

NOT DONE: `in-scope-prefixes()` and the other readers of
`NodeRef::in_scope_namespaces` walk up an element's ancestors at each call,
so asking at every element of a deep chain is quadratic in the depth: over
30,000 nested elements, each asked once, 4.3 s (x86-64 Linux, a release
build, cl plan-0710), and over 100,000, 91 s (cl plan-0666 F1). Not a crash;
owed when a host meets it. The namespace AXIS, which this item also named
until cl plan-0666, is done: a document's namespace table
(`Document::ns_table`) is built in one pass, each element's bindings from its
parent's (crates/xdm/tests/ns_table_0666.rs).

## Open: a variable's value shared (cl plan-0615, decision 1038)

NOT DONE, by decision: a sequence (`Seq`) is a `Vec`, so `Cx::local`
(crates/xpath-ir/src/ctx.rs) clones a variable's whole value at every
reference the positional filter does not take (cl plan-0600 R3), and a
map's value is copied out at each lookup (`call_item`'s `m.get(key).cloned()`,
map:get). Sharing them — `Rc`'d slices behind the frame's locals and the
map's values — is the general repair, and is owed only when a measured case
asks for it.

**The measurement that would justify it.** XT-Speedo through route A
(`examples/speedo.rs`, cl plan-0600's bench: CASES.tsv by the CL image's
cl-bench.lisp), every case route A answers byte for byte as CL does and
slower than CL, its transform's allocation sites sampled
(`SPEEDO_SITES=<its bytes / 2000> SPEEDO_UNDER=<Cx::local's clone, as
FILE:LINE>`): the item is due when such a case is past **1.5x CL** with
**half or more** of its sampled bytes under `Cx::local`'s clone (or under
the copy of a map's value). At cl plan-0615 (this port's play/0615, CL
c0ae81f9) none is: of the nine agreeing cases slower than CL, the largest
share under `Cx::local` is 28.2% (micro-subscripting-20000, 1.07x CL), the
others 14.1% or none; the map copy is 71.8% of map-wordmap4-1's bytes,
a case at 0.70x CL since XMap's index. Beyond the agreeing cases,
map-wordmap5-1 (CL times out) allocates 208 GB copying its map whole at each
map:remove, a persistent map's copy rather than a variable's.

## The oracle (decision 620)

Every applicable case CL does not pass is judged here too
(`crates/xpath-ir/tests/outside_0374.rs`): the W3C expectation, CL's verdict,
this port's, each case where this port beats CL named. A ratchet that scores
agreement with the engine (`tools/ratchet.sh`) books agreement with a
failing engine as `CL-FAIL`, never as `SAME`.

## Device owner — proposed, for David to confirm

The build host that holds the port's main runs its tiers (`tools/green.sh`, `tools/green.sh wasm`),
as it holds the port's main repository.
