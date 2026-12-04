# The checks, and how to run them

## In a fresh clone

```sh
cargo test --locked
```

This runs the tests of the ten default crates, among them the two W3C checks
that need nothing from outside the repository: every one of the 22,511 XPath
3.1 cases the engine passes, and a hand-picked 3,725 of them compared with the
engine's answer. On a 24-core x86-64 Linux host it took about a minute and a
half; with the other commands of these pages, `target/` came to 13 GB. A check whose input is not in
the repository says so and passes without running.

## What lands a change: the tiers

```sh
tools/green.sh
```

The last line is `GREEN` or `RED`. There are three tiers, each including the
default one:

| tier | what it runs | needs |
|---|---|---|
| `tools/green.sh` | every crate but the parked ones, with the default features, with none, and with `xslt`; the command; the README's numbers; the citations, when `CL_XML_VOCABULARIES` names an engine ([below](#the-citations)) | cargo with the crates already fetched (`cargo fetch`), `python3` |
| `tools/green.sh wasm` | the library crates' tests **run** on `wasm32-wasip1` | that rustup target, node |
| `tools/green.sh js` | the same tests run on `wasm32-unknown-unknown`, on node's main thread with its default stack, as a page would; the browser prototype's cells | that target, node |

As last recorded, at version 0.3.0 on arm64 macOS: the default tier 700
tests passed with the default features and 836 with `xslt`; the wasm tier 825
passed and 14 ignored with `xslt`; the js tier 813 passed and 26 ignored;
none failed. An ignored test names what the target does not have, such as a
thread.

## What needs the engine's answers

Two checks compare the port with files the Common Lisp engine writes, which
are too large to keep here. Their digests are pinned in
[frozen-inputs.tsv](frozen-inputs.tsv). You can make them with a checkout of
[the engine](https://github.com/afluentlife-loom/cl-xml-vocabularies), SBCL
and the W3C test suites; nobody outside the project has done so yet.

- **XQuery 3.1**: `crates/xpath-ir/tests/xquery_cases.rs`, with
  `QT3_XQUERY_CASES` naming the export. The export is the 7,890 cases that
  the engine passes and that need XQuery.
- **XSLT 3.0**: `tools/xslt-ratchet.sh` runs the port over the W3C XSLT 3.0
  suite and compares each answer with the engine's, and with the Swift
  port's. Its floors are in [xslt-ratchet.tsv](xslt-ratchet.tsv).

## The citations

The comments say which section of which specification a piece of code
answers. `tools/citations.sh` asks whether those sections are there:

```text
CL_XML_VOCABULARIES=../cl-xml-vocabularies tools/citations.sh
```

It reads the port's sources as text and judges every `XSLT 3.0 §9.3` and every
`spec:` key with an anchor and a quoted heading, using the Common Lisp
engine's own judge and its copies of the specifications. It fails, with the
file and line, on a section or an anchor that the document does not have, on
a heading that is not there, on a 4.0 draft cited by a number, and on a number
that names no document; and when [citations.tsv](citations.tsv), its table of
everything cited, with a link to each, is not what the sources cite now.
`tools/citations.sh write` writes the table and refuses to add such a fault
to it.

What it cannot see is a number that exists and is the wrong one.

Like the generators, it is a development step. Nothing that builds or tests
the port needs it. It needs SBCL, Quicklisp and a git checkout of the engine
that has the commit [`tools/citations.tsv`](../tools/citations.tsv) names; that
commit is in the engine's development repository, not in its published one.
`tools/green.sh` runs it when `CL_XML_VOCABULARIES` names a checkout, and says
when it did not.

## What the XSLT numbers mean

The engine passes 11,271 cases of the W3C XSLT 3.0 suite. The check can ask
the port 11,078 of the suite's cases, a set that also holds cases the engine
does not pass. Of those 11,078, since cl plan-0732:

| | cases |
|---|---:|
| the same result, byte for byte | 8,337 |
| both raise an error, with the same code | 1,693 |
| both raise an error, with different codes ([by name](xslt-err-codes.tsv)) | 57 |
| both give a result, and they differ | 200 |
| one gives a result and the other an error, or the port fails otherwise | 203 |
| the port refuses the stylesheet because it needs a schema (`XTSE1650`, `XTSE1660`); the engine, which has schemas, does not (54 where the engine raises a code of its own, [by name](xslt-refusals.tsv)) | 558 |
| the port refuses the case by name as not implemented | 30 |

The first three rows are *agreement*: 10,087 cases. On 9,509 of them the engine
also passes the W3C's own expectation, which is the number the README gives.
The 1,762 engine passes that are missing from it are 912 the check cannot ask
(mostly packages, validated sources and stylesheets with several parts), 515
refused for their schema, 161 where one side raised an error, 145 where the
results differ, and 29 not implemented.

Until cl plan-0715 the port accepted a schema and ignored it, and some cases
counted as agreement only because the answer did not show it. When it began
to refuse them the number fell from 9,087, the one time these floors have
been lowered; [xslt-ratchet.tsv](xslt-ratchet.tsv) says so beside them.

A port without schemas must refuse a stylesheet that imports one: XSLT 3.0
§27.2 requires the error `XTSE1650` of it. Where the engine raises its own
error for such a stylesheet, the port's code differs from the engine's on
purpose. Since cl plan-0688, 54 of those cases are listed by name with that
reason in [xslt-refusals.tsv](xslt-refusals.tsv), and the check fails if one
of them changes. Like every refusal, they count as neither agreement nor
disagreement, so the floors do not move for them.

## Wrong answers, and those nothing is said about

A result that differs from the engine's is not always wrong: namespace
declarations can stand in another order. Each of the 200 cases above where both
give a result and they differ, and each of the 59 where the engine raised an
error and the port gave a result, was judged by the W3C suite's own assertions
(cl plan-0727, plan-0732). 137 are wrong, and one more is wrong in both
engines. The rest meet the assertions (96), are the processor's choice (15), or
are not XSLT 3.0's (11).
[xslt-wrong-answers.tsv](xslt-wrong-answers.tsv) has a row for each.

`tools/xslt-ratchet.sh` counts the wrong ones that come with neither an error
nor a conformance notice. That number, 92, is a ceiling: it only falls. The
check also fails when a right result comes with a notice that is not in the
file with its reason, and when a result begins to differ that nobody has judged.

## What makes a change land

- No floor goes down. A floor that could go up is raised in the same change.
- A repair comes with a test that fails without it. The repair is then taken
  out again, alone, and exactly its own tests must fail.
- Where the port and the engine disagree, the specification decides; a case
  where the port is right is kept as one
  (`crates/xpath-ir/tests/outside_0374.rs`).

## Before a release

- `tools/package-check.sh` packages every published crate as crates.io
  would receive it, without publishing: it refuses a warning, a packaged
  file outside `src/`, `examples/` and the licence files (so no test data or
  exported answers ship), a home path or a host name in a packaged file, and
  a `.crate` that does not build from its own contents with only the other
  `.crate` files beside it. `crates/xml/tests/names.rs` holds each published
  crate's metadata in every tier.
- `python3 -I tools/api-diff.py OLD NEW` lists the public API's changes
  between two commits, crate by crate, from rustdoc's JSON (read on the
  stable toolchain through `RUSTC_BOOTSTRAP=1`; nothing is fetched). Under
  0.x a minor version may break anything; the list is what a release's notes
  say it broke ([Stability](../README.md#stability)).
