#!/bin/sh
# The green check (plan-0012, kept by plan-0018; the whole workspace since
# plan-0040, both generated crates back since plan-0043): `cargo test' over
# every workspace member, every target, with the default features, with
# none, and since cl plan-0601 with `xslt' (below), so a member or a test
# target that stops compiling is RED here.
# Until plan-0040 this ran four packages and the 22 xdm targets a list said
# passed; 13 xdm targets had not compiled for a month and it still said
# GREEN.
#
#   tools/green.sh          # the default tier: every member but the W3C crates
#   tools/green.sh aot      # REFUSED: aot-parity is PARKED (below)
#   tools/green.sh wasm     # and the wasm tier: the kernel crates' tests RUN on wasm32-wasip1
#   tools/green.sh js       # and the js tier: the same tests RUN on wasm32-unknown-unknown in node,
#                           # and the XSLT polyfill's cells (js/test.mjs; cl plan-0635)
#
# THE WASM TIER (cl plan-0234, David's decision 386): `cargo test --target
# wasm32-wasip1' over the kernel crates (xdm-generated, xdm, xquery-parser,
# xpath-ir, xpath-parse, xpath-ffi, xslt-runner, svg-syntax since cl
# plan-0239, xforms since cl plan-0240, and xpointer since cl plan-0709), in both feature sets, each
# test binary RUN under node's WASI preview 1 as cargo's runner
# (tools/wasi-run.mjs; node on PATH, no wasmtime). A build is not enough:
# with NS_BASE fitted every kernel crate built for wasm32-wasip1, yet document
# order broke at the 4,096th node (order_key's usize shift; cl plan-0219), and
# every parse aborted because the kernel ran its parser on a thread, which
# WASI preview 1 has not (cl plan-0234) — each found only by running. A test
# that needs what WASI preview 1 has not (a thread, a child process) is
# ignored there by name with that reason (cfg_attr ... ignore).
#
# THE JS TIER (cl plan-0559, David's decision 916): the wasm tier's kernel
# crates and tests built for wasm32-unknown-unknown — the target a page loads
# — and RUN in node as a page runs them: on node's MAIN thread with its
# DEFAULT stack (no worker, no --stack-size), every file, clock, environment
# and thread the kernel asks for answered by the kernel's host
# (crates/xdm/src/host.rs) over raw imports from `xdm_host', which
# tools/js-run.mjs answers by hand (no binding generator). std's stdout
# discards on that target, so libtest's report reaches node through the
# linker: std's four stdout writers wrapped (--wrap, their v0 names read from
# the installed libstd rlib) and left undefined for node to answer. The
# tier builds in its own profile, `js' (the workspace Cargo.toml): the dev
# profile's checks at opt-level 2, the frames a page's shipped build runs —
# a debug build's reader overflows a page's stack on an ordinary query
# (cl plan-0559 S1). A test that needs what a page has not (a thread, a child
# process, a fixture written to disk) is ignored there by name with that
# reason, as on wasm32-wasip1.
#
# THE RUN-TIME XSLT COMPILER (cl plan-0601, David's decision 1014): route A,
# xpath-ir's `xslt' feature (and xpath-parse's, xforms' and xpath-ffi's,
# which carry it), is the port's user-facing XSLT tier — host XSLT, and
# fn:transform from host XPath and XQuery (ADMISSION.md). It is in no crate's
# default, so the device builds stay without it; every tier runs a THIRD
# feature set, `--features xslt', over the same packages, so route A, its
# allocation ratchet (xpath-ir tests/hot_paths_xslt_0600.rs) and its cells
# (tests/xslt_entry_0601.rs) are RED here natively, on wasm32-wasip1 and on
# wasm32-unknown-unknown. Its agreement with the CL engine over the W3C XSLT
# 3.0 suite is tools/xslt-ratchet.sh's, whose oracle is out of the tree.
#
# PARKED (ADMISSION.md; cl plan-0374, David's decision 621). This port
# carries what its named host scenarios need — the XForms / SVG scene runtime,
# host XPath and host XSLT — and refuses the rest by ONE cause name. Out of
# every tier here, the code kept: `aot-parity' (the AOT tier below, refused by
# name; its ratchet tools/ratchet.sh no longer held; decision 1015) and
# `xquery-40-parity' (the test targets behind the `parked' feature of
# xpath-ir and xquery-parser, which no feature set enables).
#
# THE AOT TIER (parked since cl plan-0374; what it was), by name, with the reason (plan-0043 S4, cl plan-0056): the
# W3C XSLT 3.0 cases the printer compiles, 4,592 generated modules, in 64
# shard crates crates/stylesheets/xslt30-NN (a test set each or several, a
# set over 1 MB of Rust in parts; docs/aot-shards.tsv) and the umbrella
# xslt30-stylesheets, whose example is the ratchet's runner (tools/ratchet.sh
# judges the cases; each shard's own test checks only its registry). Until
# cl plan-0056 they were ONE crate of 69 MB: one rustc peaking at ~21 GB,
# 22.1 GB for this tier's process tree on afluentlife128, so a 15 GB host
# could not build it (plan-0040 F3; 3 h 21 min of swapping on WSL). Split,
# cargo runs one rustc per shard per job, each under 1 GB. Measured on
# afluentlife128 (16 cores) from an empty target/ (tools/tree-peak.sh over
# this script): 4.8-5.4 GB tree peak, 110-126 s, at the default 16 jobs;
# 2.7 GB at CARGO_BUILD_JOBS=8; 2.5 GB, 297 s, at 1 (that peak is the
# default tier's universe test; the shards' own is 1.7 GB). Figures and the
# user's path: docs/aot-user-guide.md. So it is in the tier, not in every
# run, for its time: every shard's library, its registry test and the
# runner, in both feature sets; no lib-test (the libraries have no unit
# tests, and a lib-test is a second front end); no doc tests; debuginfo off
# for the shards (the workspace Cargo.toml's generated block); and WITHOUT
# incremental compilation — over the old single crate's incremental state a
# rebuild peaked at 50 GB against 13 GB.
#
# THE SHIPPED GRAPH, in every tier (cl plan-0247, David's decision 439):
# every script that builds or proves a shipped xpath-ffi library builds it
# `-p weft-xpath-ffi' (cl plan-0241, 406), and under -p its uniffi has its
# default features alone; the whole workspace's graph adds `cli' (and
# `bindgen') through crates/uniffi-bindgen, and a library built with it
# carries the generator (cl plan-0234, 387). `cargo tree -p weft-xpath-ffi -e
# features -i uniffi' answers for the graph a -p build resolves, offline
# and without building anything: RED if `cli' is in it.
cd "$(dirname "$0")/.." || exit 2
# the cargo on PATH (cl plan-0219, decision 335b: a Homebrew rustup has no
# $HOME/.cargo/bin), else rustup's default home when it is there
cargo=$(command -v cargo || true)
[ -n "$cargo" ] || [ ! -x "$HOME/.cargo/bin/cargo" ] || cargo=$HOME/.cargo/bin/cargo
[ -n "$cargo" ] || { echo "no cargo on PATH or in \$HOME/.cargo/bin" >&2; echo RED; exit 1; }
C="nice -n 10 $cargo"
tier=${1:-default}
case $tier in
  default|wasm|js) ;;
  aot) echo "aot: PARKED — aot-parity (ADMISSION.md; cl plan-0374, decision 621): not a green tier" >&2; exit 2 ;;
  *) echo "usage: $0 [wasm|js]" >&2; exit 2 ;;
esac
fail=0
out=$($cargo tree --offline -p weft-xpath-ffi -e features -i uniffi 2>&1); rc=$?
if [ $rc != 0 ] || echo "$out" | grep -q 'uniffi feature "cli"'; then
  echo "$out" | sed "s/^/xpath-ffi: /"
  echo "xpath-ffi: uniffi's \`cli' in the shipped graph, or no graph (cargo tree -p weft-xpath-ffi -e features -i uniffi exited $rc)"; fail=1
else
  echo "xpath-ffi: uniffi without \`cli' in the shipped graph (cargo tree -p weft-xpath-ffi -e features -i uniffi)"
fi
# THE COMMAND (cl plan-0655: crates/xml, the `weft' binary) depends on
# xpath-ir and xpath-parse WITH `xslt'; resolver 2 unifies the features of the
# packages a build selects, so in the workspace runs it would turn `xslt' on
# for every feature set and the default and no-features sets would no longer
# test the crates without it. It is excluded from them and tested in a run
# of its own, after them.
for f in "" "--no-default-features" "--features xslt"; do
  out=$($C test -q --workspace --exclude 'xslt30-stylesheets*' --exclude weft-xml $f --no-fail-fast 2>&1); rc=$?
  echo "$out" | grep -E 'FAILED|panicked|^error|FROZEN:' | sed "s/^ *//; s/^/workspace${f:+ $f}: /"
  echo "workspace${f:+ $f}: $(echo "$out" | grep -E '^test result' | awk '{p+=$4; f+=$6} END{print NR" test targets, "p" passed, "f" failed"}')"
  [ $rc = 0 ] || { echo "workspace${f:+ $f}: cargo test exited $rc"; fail=1; }
done
out=$($C test -q -p weft-xml --no-fail-fast 2>&1); rc=$?
echo "$out" | grep -E 'FAILED|panicked|^error' | sed "s/^ *//; s/^/the command: /"
echo "the command (-p weft-xml): $(echo "$out" | grep -E '^test result' | awk '{p+=$4; f+=$6} END{print NR" test targets, "p" passed, "f" failed"}')"
[ $rc = 0 ] || { echo "the command: cargo test exited $rc"; fail=1; }
# README.md's numbers are the floors' (cl plan-0710)
python3 -I tools/readme-numbers.py check || fail=1
# The citations (cl plan-0716, decision 1226): every section the sources cite
# is there, by the engine's judge at the commit tools/citations.tsv pins. A
# development step, as the generators are: run when an engine checkout is
# named, and said when not; no build or test of the port needs it.
if [ -n "${CL_XML_VOCABULARIES:-}" ]; then
  tools/citations.sh check || fail=1
else
  echo "citations: NOT RUN, CL_XML_VOCABULARIES names no engine checkout (tools/citations.sh)"
fi
# after the workspace, back to back: built alone, the crates' dependencies
# resolve their features differently from the workspace run, so it has a
# build of its own (kept in target/ once made)
if [ $tier = aot ]; then
  for f in "" "--no-default-features"; do
    out=$(CARGO_INCREMENTAL=0 $C test -q -p 'xslt30-stylesheets*' $f --no-fail-fast 2>&1); rc=$?
    echo "$out" | grep -E 'FAILED|panicked|^error' | sed "s/^/aot${f:+ $f}: /"
    echo "aot${f:+ $f}: xslt30-stylesheets and its shards $(echo "$out" | grep -E '^test result' | awk '{p+=$4; f+=$6} END{print NR" test targets, "p" passed, "f" failed"}')"
    [ $rc = 0 ] || { echo "aot${f:+ $f}: cargo test exited $rc"; fail=1; }
  done
fi
if [ $tier = wasm ]; then
  node=$(command -v node || true)
  if [ -z "$node" ]; then
    echo "wasm: no node on PATH (the tier's WASI runner, tools/wasi-run.mjs)" >&2; fail=1
  else
    kernel="-p weft-xdm-generated -p weft-xdm -p weft-xquery-parser -p weft-xpath-ir -p weft-xpath-parse -p weft-xpath-ffi -p weft-xslt-runner -p weft-svg-syntax -p weft-xforms -p weft-xpointer"
    for f in "" "--no-default-features" "--features xslt"; do
      out=$(CARGO_TARGET_WASM32_WASIP1_RUNNER="$node $PWD/tools/wasi-run.mjs" $C test -q --target wasm32-wasip1 $kernel $f --no-fail-fast 2>&1); rc=$?
      echo "$out" | grep -E 'FAILED|panicked|^error|RuntimeError|RangeError' | sed "s/^ *//; s/^/wasm${f:+ $f}: /"
      echo "wasm${f:+ $f}: the kernel crates on wasm32-wasip1 $(echo "$out" | grep -E '^test result' | awk '{p+=$4; f+=$6; i+=$8} END{print NR" test targets, "p" passed, "f" failed, "i" ignored"}')"
      [ $rc = 0 ] || { echo "wasm${f:+ $f}: cargo test exited $rc"; fail=1; }
    done
  fi
fi
if [ $tier = js ]; then
  node=$(command -v node || true)
  lib=$(rustc --print sysroot 2>/dev/null)/lib/rustlib/wasm32-unknown-unknown/lib
  writers=$(strings -a "$lib"/libstd-*.rlib 2>/dev/null | grep -oE '_RNvXs[a-z0-9]*_NtNtCs[A-Za-z0-9]+_3std2io5stdioNtB5_(6Stdout|10StdoutLock)NtB7_5Write(5write|9write_all)$' | sort -u)
  if [ -z "$node" ]; then
    echo "js: no node on PATH (the tier's runner, tools/js-run.mjs)" >&2; fail=1
  elif [ $(echo "$writers" | grep -c .) != 4 ]; then
    echo "js: std's four stdout writers not found in $lib (found: $(echo $writers))" >&2; fail=1
  else
    flags="-C link-arg=-zstack-size=16777216 -C link-arg=--allow-undefined"
    for w in $writers; do flags="$flags -C link-arg=--wrap=$w"; done
    kernel="-p weft-xdm-generated -p weft-xdm -p weft-xquery-parser -p weft-xpath-ir -p weft-xpath-parse -p weft-xpath-ffi -p weft-xslt-runner -p weft-svg-syntax -p weft-xforms -p weft-xpointer"
    for f in "" "--no-default-features" "--features xslt"; do
      out=$(CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="$flags" CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="$node $PWD/tools/js-run.mjs" $C test -q --profile js --target wasm32-unknown-unknown $kernel $f --no-fail-fast 2>&1 </dev/null); rc=$?
      echo "$out" | grep -E 'FAILED|panicked|^error|TRAPPED|import this host' | sed "s/^ *//; s/^/js${f:+ $f}: /"
      echo "js${f:+ $f}: the kernel crates on wasm32-unknown-unknown in node $(echo "$out" | grep -E '^test result' | awk '{p+=$4; f+=$6; i+=$8} END{print NR" test targets, "p" passed, "f" failed, "i" ignored"}')"
      [ $rc = 0 ] || { echo "js${f:+ $f}: cargo test exited $rc"; fail=1; }
    done
    # THE XSLT POLYFILL (cl plan-0635, decision 1056): route A behind an
    # XSLTProcessor-shaped API, js/xslt-polyfill.mjs over the module the
    # `--features xslt' run above built from crates/xpath-ir/examples/
    # xslt_polyfill.rs (a cdylib) — its cells, js/test.mjs, in node
    poly=target/wasm32-unknown-unknown/js/examples/xslt_polyfill.wasm
    if [ ! -f $poly ]; then
      echo "js polyfill: $poly not built"; fail=1
    else
      out=$($node js/test.mjs $poly 2>&1); rc=$?
      echo "$out" | grep -E '^FAIL' | sed "s/^/js polyfill: /"
      echo "js polyfill: $(echo "$out" | tail -1)"
      [ $rc = 0 ] || { echo "js polyfill: node js/test.mjs exited $rc"; fail=1; }
    fi
    # XPOINTER IN A PAGE (cl plan-0709, decision 1208): the glue and the htmx
    # extension, js/xpointer-test.mjs, over the module the runs above built
    # from crates/xpointer/examples/xpointer_page.rs (no htmx loaded)
    xpm=target/wasm32-unknown-unknown/js/examples/xpointer_page.wasm
    if [ ! -f $xpm ]; then
      echo "js xpointer: $xpm not built"; fail=1
    else
      out=$($node js/xpointer-test.mjs $xpm 2>&1); rc=$?
      echo "$out" | grep -E '^FAIL' | sed "s/^/js xpointer: /"
      echo "js xpointer: $(echo "$out" | tail -1)"
      [ $rc = 0 ] || { echo "js xpointer: node js/xpointer-test.mjs exited $rc"; fail=1; }
    fi
  fi
fi
echo "xslt30-stylesheets and its shards: PARKED — aot-parity (ADMISSION.md); not a tier"
echo "xpath-ir's \`parked' test targets: PARKED — xquery-40-parity (ADMISSION.md); not built"
echo "the \`xquf' test targets (xforms pul_export_0443, xquf_replace_value_0517, xquf_copy_modify_0534 and xquf_remaining_0573, the update export's ratchet runs; xpath-ffi remote_xpath_0433): PARKED — xquf-eval (ADMISSION.md, cl plan-0457); not built; the receiver (xforms pul_0433, pul_receiver_0444, pul_modes_0500, pul_owed_0522, pul_unreceived_0529) is in the tiers"
[ $tier = wasm ] || echo "the kernel crates on wasm32-wasip1: the wasm tier, not run (tools/green.sh wasm; cl plan-0234)"
[ $tier = js ] || echo "the kernel crates on wasm32-unknown-unknown in node: the js tier, not run (tools/green.sh js; cl plan-0559)"
[ $fail = 0 ] && { echo GREEN; exit 0; } || { echo RED; exit 1; }
