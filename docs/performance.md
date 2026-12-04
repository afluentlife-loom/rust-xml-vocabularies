# Performance: what was measured, and how

## The comparison

<!-- comparison -->
Saxonica's [XT-Speedo](https://github.com/Saxonica/XT-Speedo) benchmark, at
commit `5465a748`: 130 XSLT cases, most of them small. Four engines on one
machine (an Apple silicon Mac, 18 cores, 48 GiB, macOS 27.0.1); the table is over the **93 cases that all four ran
correctly**.

A number is a time divided by Saxon-HE 13.0's time for the same case; the
table gives the geometric mean of the 93. Below 1 is faster than Saxon-HE
13.0.

| engine | end to end | faster than Saxon-HE 13.0 on | slower on |
|---|---:|---:|---:|
| this port, commit `0de9eb0` | 0.755 | 70 | 23 |
| Saxon-HE 13.0 on OpenJDK 27.0.1 | 1 | | |
| SaxonC-HE 12.9 | 1.264 | 36 | 57 |
| cl-xml-vocabularies, commit `19663355f` | 1.229 | 22 | 71 |

This port by stage, over the same 93:

| stage | this port / Saxon-HE 13.0 |
|---|---:|
| compile the stylesheet | 0.581 |
| parse the source | 0.811 |
| transform and serialize | 0.932 |

Measured 2026-12-03 (process record cl plan-0729; the harness cl plan-0644's), the
numbers written from that run's table, [`xt-speedo-run.tsv`](xt-speedo-run.tsv),
by `tools/readme-numbers.py`.
<!-- /comparison -->

## How it was measured

- Each engine ran each case 5 times and the best total counts. Saxon-HE ran
  every case in one JVM, so it was warm; this port ran a case's 5 runs in one
  process.
- The time covers reading the files, compiling, parsing, transforming and
  serializing.
- A case counts for an engine only when its output satisfies the benchmark's
  own assertion, judged by two judges (the engine's XPath and Saxon's).
- This port was a release build (`lto`, one codegen unit).
- Every engine read external entities (Saxon's default; this port's
  example with `SPEEDO_TRUST_EXTERNAL`, the Common Lisp engine with
  `*trust-external*`), and Saxon-HE's JDK parser ran with its element-depth
  limit lifted (`-Djdk.xml.maxElementDepth=0`): docbook-tests-001 and
  xsltmark-depth need them, and joined the table with this run.
- A case that timed out was run again, alone; no case here did.

## What it does not say

<!-- not-in-table -->
- **37 of the 130 cases are not in the table**, because at least one of the
  four engines failed them or answered them wrongly. This port fails 22 and
  gets 3 wrong; 15 use the XSLT 3.0 drafts' map syntax, which every engine
  here refuses.
<!-- /not-in-table -->
- The set is mostly small sources and short runs. The largest source is a few
  megabytes; nothing here measures a document larger than memory, which the
  port can read only where the stylesheet streams it.
- It is one machine and one operating system. No such comparison has been
  made on x86-64 or on Linux.
- A geometric mean of ratios treats a case of half a millisecond and one of
  two seconds alike.

## Timing this port yourself

The harness that runs all the engines is not published. This port's side of
it is an example: it takes a tab-separated file of cases (name, stylesheet,
source, initial template, schema; `-` for none), a directory for outputs, a
number of runs and one case's name, and prints the time, bytes and
allocations of each stage.

```sh
printf 'catalog\tcorpus/catalog.xsl\tcorpus/catalog.xml\t-\t-\n' > cases.tsv
cargo run --locked --release -p weft-xpath-ir --features xslt --example speedo -- cases.tsv speedo-out 5 catalog
```
