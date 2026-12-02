# Compiling your own stylesheet to Rust, and testing it

The CL engine (cl-xml-vocabularies) compiles an XSLT stylesheet to a Rust
crate over this repository's `xdm` kernel: the engine's own compiled form,
printed as Rust by `tools/compile-stylesheet-rust.lisp`. You then build,
run and test that crate with cargo, like any other. This page is the path,
with the time and memory it took on a measured machine (cl plan-0056).

## What you need

- this repository, and rustup's cargo (`~/.cargo/bin` first on PATH);
- a cl-xml-vocabularies checkout with SBCL and Quicklisp (the CL tree);
- the CL tree finds this one through `RUST_XML_VOCABULARIES` (or a
  checkout nested in it or beside it).

## 1. Compile the stylesheet to a crate

From the CL tree's root:

    RUST_XML_VOCABULARIES=/path/to/rust-xml-vocabularies \
    sbcl --non-interactive --load ~/quicklisp/setup.lisp \
         --eval '(load "tools/compile-stylesheet-rust.lisp")' \
         --eval '(cl-xml-vocabularies/rust-stylesheet:compile-stylesheet-to-rust "/path/to/mine.xsl" :name "mine")'

This writes `crates/stylesheets/mine/` here — `Cargo.toml`, `src/lib.rs`
(the stylesheet as one `transform` function and its `OUTPUT` parameters)
and `examples/run.rs` — and prints its size. Every directory under
`crates/stylesheets/` is a workspace member, so nothing else needs editing.
Recompiling rewrites those three files and nothing else of the directory.

If the printer meets something it does not compile yet it stops with an
UNSUPPORTED error naming it (a "door"); `docs/door-census.md` lists the
doors over the W3C suite. One that a real stylesheet meets often: a file
named by a constant path (`document('other.xml')`, `xsl:source-document`)
is refused when compiled this way, because the printer prints a path only
under a corpus root its caller gives it, so that a crate names no host's
path, and this call gives none (cl plan-0050 S5).

## 2. Run it

    cargo run -q -p mine-stylesheet --example run -- input.xml

prints the serialized result (exit 1 with the error code on a dynamic
error).

## 3. Test it

Put your tests in `crates/stylesheets/mine/tests/` (recompiling leaves them
alone). `xslt_runner::run_text` parses a source text, runs the transform
and serializes the result with the stylesheet's output parameters:

    // crates/stylesheets/mine/tests/answers.rs
    const SOURCE: &str = include_str!("source.xml");
    const EXPECTED: &str = include_str!("expected.xml");

    #[test]
    fn answers_as_expected() {
        let out = xslt_runner::run_text(mine_stylesheet::transform, &mine_stylesheet::OUTPUT, SOURCE)
            .expect("the transform raised");
        assert_eq!(out, EXPECTED);
    }

    cargo test -p mine-stylesheet

A good expected text is the CL engine's own answer for the same stylesheet
and source: the compiled crate's claim is that it answers as the engine
does.

## Measured

Measured 2026-10-30 on afluentlife128: Apple silicon, 16 cores, 128 GB,
macOS; SBCL 2.6.9, cargo / rustc 1.99.0. Peak memory is the summed resident
memory of the command's whole process tree (`tools/tree-peak.sh CMD`,
sampled every 0.5 s), not one process. "Cold" is an empty target directory,
so the kernel (xdm, xdm-generated, xslt-runner and the eight crates.io
crates they use) is built too; "default" jobs is 16 here.

Two stylesheets: an ordinary one, the W3C case select-3801 (its module is
the median size of the suite's compiled cases), and a large real one,
DocBook XSL 1.79.1's `roundtrip/normalise2sections.xsl` (75 KB, 33
templates; the largest real stylesheet in the suite that compiles with no
door — DocBook's `html/docbook.xsl` itself still meets doors), over a
small flat DocBook article. Each test compares the crate's answer with the
CL engine's for the same pair (and the DocBook one checks the nesting).

| step | select-3801 | normalise2sections |
|---|---:|---:|
| Rust printed (`src/lib.rs`) | 8 KB | 196 KB |
| 1. compile (the sbcl command) | 2 s, 218 MB | 2 s, 216 MB |
| 3. `cargo test`, cold, default jobs | 4 s, 579 MB | 4 s, 656 MB |
| 3. `cargo test`, cold, `CARGO_BUILD_JOBS=1` | 9 s, 489 MB | 9 s, 486 MB |
| 3. `cargo test`, the crate alone (kernel built) | 1 s | 1 s, 249 MB |
| 3. `cargo test` after editing the test | under 1 s | 1 s, 112 MB |

The compile step's first run in a fresh CL image took 12 s and 506 MB;
later runs 2 s, the CL tree's compiled files then current. A user's own
stylesheet is far inside a reasonably sized machine: under 1 GB, seconds.

## The W3C conformance tier on your machine

The suite's compiled cases — 4,592 modules, the AOT tier — are 64 crates,
`crates/stylesheets/xslt30-01` … `xslt30-64` (a test set each or several;
a set over 1 MB of Rust in parts; `docs/aot-shards.tsv` says which), and
the umbrella `xslt30-stylesheets` whose example is the ratchet's runner.

    tools/green.sh aot                      # every crate, both feature sets, and the rest of the workspace
    cargo test -p xslt30-stylesheets-07     # one shard
    tools/ratchet.sh                        # every case against the engine's answer (needs the CL tree)

Until cl plan-0056 the tier was one 69 MB crate: one rustc of about 21 GB,
so a 16 GB machine could not build it. cargo runs one rustc per crate per
job, and each shard's is under 1 GB, so the peak is set by the job count —
by default the number of cores. On a machine with little memory and many
cores, `CARGO_BUILD_JOBS=4 tools/green.sh aot` bounds it further.

Measured on the same machine, `tools/green.sh aot` from an empty target
directory (the whole workspace, both feature sets, then every W3C crate),
the tree's peak:

| jobs | peak | wall |
|---|---:|---:|
| 16 (the default here) | 4.8-5.4 GB (two runs) | 110-126 s |
| 8 | 2.7 GB | 121 s |
| 1 | 2.5 GB | 297 s |

At 1 job the peak is one test binary of the default tier (xpath-ir's
`universe`, 2.4 GB); the W3C crates' own is the runner's link, 1.7 GB.
The W3C crates alone (`cargo test -p 'xslt30-stylesheets*'` over a built
kernel): 4.9 GB in 26 s at 16 jobs, 1.7 GB in 165 s at 1. The one crate
before cl plan-0056: 22.1 GB, 256 s.

These figures are from that one 128 GB machine. The tier has not yet been
measured on a 16 GB one. The peak follows the job count rather than the
machine's memory, so 16 jobs should still peak near 5 GB; a machine with
more cores than that runs more jobs by default (24 cores: roughly 7-8 GB,
predicted, not measured). On a small machine with many cores, start with
`CARGO_BUILD_JOBS=8`.
