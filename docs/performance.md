# Performance: what was measured, and how

## The comparison

Saxonica's [XT-Speedo](https://github.com/Saxonica/XT-Speedo) benchmark, at
commit `5465a748`: 130 XSLT cases, most of them small. Five engines on one
machine (an Apple silicon Mac, 18 cores, 48 GiB, macOS 27.0.1); the table
below is four of them, over the **89 cases that all four ran correctly**.

A number is a time divided by Saxon-HE 13.0's time for the same case; the
table gives the geometric mean of the 89. Below 1 is faster than Saxon-HE
13.0.

| engine | end to end | faster than Saxon-HE 13.0 on | slower on |
|---|---:|---:|---:|
| this port, commit `f54b50c` | 0.675 | 75 | 14 |
| Saxon-HE 13.0 on OpenJDK 27.0.1 | 1 | | |
| SaxonC-HE 12.9.0 | 1.205 | 32 | 57 |
| cl-xml-vocabularies, commit `00fa49b6` | 1.244 | 20 | 69 |

The engine's own README says 1.247 for itself: the same commit, another run.

This port by stage, over the same 89:

| stage | this port / Saxon-HE 13.0 |
|---|---:|
| compile the stylesheet | 0.452 |
| parse the source | 0.760 |
| transform and serialize | 0.801 |

Measured 2026-12-01 (process records cl plan-0644, which built the
harness, and cl plan-0686).

## How it was measured

- Each engine ran each case 5 times and the best total counts. Saxon-HE ran
  every case in one JVM, so it was warm; this port ran a case's 5 runs in one
  process.
- The time covers reading the files, compiling, parsing, transforming and
  serializing.
- A case counts for an engine only when its output satisfies the benchmark's
  own assertion, judged by two judges (the engine's XPath and Saxon's).
- This port was a release build (`lto`, one codegen unit).

## What it does not say

- **41 of the 130 cases are not in the table**, because at least one of the
  four engines failed them. This port fails 25 and gets 3 wrong.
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
