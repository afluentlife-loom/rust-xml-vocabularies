#!/bin/sh
# The run-time XSLT compiler's ratchet (cl plan-0601, David's decision 1014):
# route A — xpath-ir's `xslt' feature, the port's host-XSLT tier — over the
# W3C XSLT 3.0 suite, judged case by case against two oracles that stay out
# of the tree, its agreement per feature area held to docs/xslt-ratchet.tsv's
# floors (raised by `--book', never lowered):
#
#   XDM_CORPUS_ROOT=SUITE-ROOT XSLT_ENGINE_ANSWERS=DIR XSLT_SWIFT_EXPORT=FILE tools/xslt-ratchet.sh [--book]
#
#   cl     $XSLT_ENGINE_ANSWERS: the CL engine's answers, written in a cold CL
#          image by tools/xslt-engine-answers.lisp ANSWERS (every case its
#          wider shape asks: stylesheet, static, template and tunnel
#          parameters, an initial mode, the source-less default entry, a
#          stylesheet CL refuses; xsl:evaluate enabled, as CL's xslt30 driver
#          runs the suite) with CL's verdicts beside them (cl-verdicts.tsv),
#          so the CL PASSES route A agrees on are counted (decision 620);
#   swift  $XSLT_SWIFT_EXPORT: the export the Swift port's W3CSuiteTests read
#          (cl tools/emit-xslt30-corpus.lisp, xslt30-cases.json), written as
#          an oracle directory by tools/swift-export-oracle.py.
#
# An error is compared by its code (cl plan-0637, decision 1077): a case both
# raise at different codes is ERR-CODE, held by name to docs/xslt-err-codes.tsv
# (tools/xslt-ratchet.py's book, written anew by `--book'), so a change of
# code is RED until booked; the script's own cells run first. A refusal moved
# away from the oracle's code on purpose (route A, a basic processor, at the
# code XSLT 3.0 §27.2 requires of it) is held by name to
# docs/xslt-refusals.tsv, written by hand with a reason a row (cl plan-0688).
# A wrong answer with neither an error nor a conformance notice counts against
# a ceiling, docs/xslt-wrong-answers.tsv (tools/xslt-notices.py, cl plan-0727).
#
# Each input must be the bytes docs/frozen-inputs.tsv pins under its
# variable (checked here as crates/xpath-ir/tests/frozen_inputs.rs checks
# it); an oracle not given is fetched from the CL project's table store by
# its row's fetch path (tools/frozen-fetch.py, cl plan-0718), and one neither
# given nor fetchable is NOT RUN, said by name, and the script is RED
# only for a run below a floor, a moved input, or a run that fails. SUITE-ROOT
# is the W3C XSLT 3.0 suite's directory (xslt30-test-6f8fd9e966ae).
cd "$(dirname "$0")/.." || exit 2
cargo=$(command -v cargo || true)
[ -n "$cargo" ] || [ ! -x "$HOME/.cargo/bin/cargo" ] || cargo=$HOME/.cargo/bin/cargo
[ -n "$cargo" ] || { echo "no cargo on PATH or in \$HOME/.cargo/bin" >&2; echo RED; exit 1; }
book=""; [ "$1" = "--book" ] && book=--book
[ -n "$XDM_CORPUS_ROOT" ] || { echo "set \$XDM_CORPUS_ROOT to the W3C XSLT 3.0 suite's directory" >&2; echo RED; exit 2; }
work=${XSLT_RATCHET_OUT:-target/xslt-ratchet}; rm -rf "$work"; mkdir -p "$work"
fail=0
# the digest of a file, or of a directory as frozen-inputs.tsv's rule takes it
digest() {
  if [ -d "$1" ]; then (cd "$1" && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256 | shasum -a 256 | cut -d' ' -f1)
  else shasum -a 256 < "$1" | cut -d' ' -f1; fi
}
pinned() { awk -F'\t' -v v="\$$1" '$1==v {print $2}' docs/frozen-inputs.tsv; }
$cargo build --offline -q --release -p weft-xpath-ir --features xslt --example xslt > "$work/build.log" 2>&1 || { tail -20 "$work/build.log"; echo "the XSLT run did not build"; echo RED; exit 1; }
run=target/release/examples/xslt
{ python3 -I tools/xslt-ratchet.py --cells > "$work/cells.txt" && python3 -I tools/xslt-notices.py --cells >> "$work/cells.txt"; } || { cat "$work/cells.txt"; echo "the ratchet's own cells failed"; echo RED; exit 1; }
for oracle in cl swift; do
  case $oracle in
    cl) var=XSLT_ENGINE_ANSWERS; input=$XSLT_ENGINE_ANSWERS; dir=$input ;;
    swift) var=XSLT_SWIFT_EXPORT; input=$XSLT_SWIFT_EXPORT; dir=$work/swift-oracle ;;
  esac
  # not given: fetched from the table store by its row's fetch path, handed
  # back only as the pinned bytes (tools/frozen-fetch.py, cl plan-0718)
  if [ -z "$input" ]; then
    got=$(FROZEN_FETCH_DIR="$work/fetched" python3 -I tools/frozen-fetch.py $var 2> "$work/$oracle-fetch.txt") && input=${got#export $var=}
    [ -n "$input" ] || { echo "$oracle: NOT RUN (no \$$var; $(sed 's/^frozen-fetch: //' "$work/$oracle-fetch.txt" | head -1))"; continue; }
    echo "$oracle: \$$var fetched from the table store: $input"
    [ $oracle = cl ] && dir=$input
  fi
  got=$(digest "$input"); want=$(pinned $var)
  if [ "$got" != "$want" ]; then echo "$oracle: \$$var is $got, docs/frozen-inputs.tsv pins $want"; fail=1; continue; fi
  [ $oracle = swift ] && { python3 -I tools/swift-export-oracle.py "$input" "$dir" > "$work/swift-oracle.log" || { echo "swift: the export did not convert"; fail=1; continue; }; }
  $run "$dir" --jobs "${XSLT_RATCHET_JOBS:-8}" --verdicts "$work/$oracle-verdicts.tsv" --notices "$work/$oracle-notices.tsv" > "$work/$oracle-run.txt" 2>&1 || { echo "$oracle: the run failed"; tail -5 "$work/$oracle-run.txt"; fail=1; continue; }
  echo "$oracle: $(head -1 "$work/$oracle-run.txt")"
  cl=""; [ -f "$dir/cl-verdicts.tsv" ] && cl="--cl $dir/cl-verdicts.tsv"
  python3 -I tools/xslt-ratchet.py $oracle "$work/$oracle-verdicts.tsv" docs/xslt-ratchet.tsv --codes docs/xslt-err-codes.tsv --refusals docs/xslt-refusals.tsv $cl $book > "$work/$oracle-floors.txt"; rc=$?
  grep -E '^RED|BOOKED|floor|cases,' "$work/$oracle-floors.txt" | grep -v '	at$' | sed "s/^/  /"
  [ $rc = 0 ] || fail=1
  # the wrong answers no error and no conformance notice goes with, a ceiling
  # (cl plan-0727); judged over the CL engine's answers, the whole manifest
  [ $oracle = cl ] && { python3 -I tools/xslt-notices.py "$work/cl-verdicts.tsv" "$work/cl-notices.tsv" docs/xslt-wrong-answers.tsv $book > "$work/cl-wrong.txt"; rc=$?; sed "s/^/  /" "$work/cl-wrong.txt"; [ $rc = 0 ] || fail=1; }
done
echo "per case: $work/*-verdicts.tsv"
[ $fail = 0 ] && { echo GREEN; exit 0; } || { echo RED; exit 1; }
