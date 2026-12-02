#!/bin/sh
# The number-words differential (plan-0025 S3): the CL engine's CLDR
# spellings (tools/rbnf-differential.lisp over src/fn/rbnf.lisp) against
# the kernel's (crates/xdm/src/rbnf.rs over the generated
# rbnf_data.rs, the rbnf_table example) — every locale x every rule set x
# a spread of numbers, and the rule-set choice for fn:format-integer.
#
#   CL=path/to/cl-xml-vocabularies tools/rbnf-differential.sh
#
# Where the engine falls back to its English hand table the kernel says
# ENGLISH, and its caller does the same; those cells are not compared.
# Output: the count of cells that differ (0 is the pass), the diffs in $OUT.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cl=${CL:-$(cd "$root/.." && pwd)}
out=${OUT:-${TMPDIR:-/tmp}/rbnf-differential}
rm -rf "$out"; mkdir -p "$out"
( cd "$cl" && CL_SOURCE_REGISTRY="$cl//:" sbcl --dynamic-space-size 3072 --non-interactive --load ~/quicklisp/setup.lisp \
      --eval '(asdf:load-system :cl-xml-vocabularies/xpath-fn)' \
      --load "$root/tools/rbnf-differential.lisp" "$out/cl.tsv" ) > "$out/lisp.log" 2>&1 \
    || { echo "!! lisp side failed; see $out/lisp.log" >&2; exit 1; }
( cd "$root" && cargo run -q --release -p weft-xdm --example rbnf_table ) > "$out/rust.tsv"
paste "$out/cl.tsv" "$out/rust.tsv" | awk -F'\t' -v out="$out/differ.tsv" '
    $1 == "CHOICE" { n++; if ($12 == "ENGLISH") { english++; next } if ($6 != $12) { d++; print > out } next }
    { n++; if ($4 != $8 || $1 != $5 || $2 != $6 || $3 != $7) { d++; print > out } }
    END { printf "%d cells, %d left to the English hand table, %d differ\n", n, english, d + 0; exit (d > 0) }'
