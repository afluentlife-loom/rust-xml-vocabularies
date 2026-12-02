#!/bin/sh
# The identity differential: parse, then serialize, the same documents
# through the Rust kernel and the Lisp engine, and diff the text.
#
#   tools/identity-differential.sh FILE...          # named files
#   tools/identity-differential.sh --sample [N]     # every N-th small
#                                                   # XML input of the
#                                                   # XSLT 3.0 suite (22)
#
# Output: one line per file — SAME, DIFF, or which side refused — and a
# tally. The per-file texts stay in $OUT for inspection. The Lisp side
# needs the parent checkout one directory up (ASDF resolves the system
# from ~/quicklisp/local-projects); the Rust side is the `identity`
# example, so the library itself stays free of host I/O.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
parent=$(cd "$root/.." && pwd)
out=${OUT:-${TMPDIR:-/tmp}/identity-differential}
rm -rf "$out"; mkdir -p "$out/rs" "$out/cl"

if [ "${1:-}" = "--sample" ]; then
    step=${2:-22}
    set -- $(cd "$parent" && find test/xslt30-test/tests -name '*.xml' -size -20k -size +1k \
        | grep -v catalog | sort | awk -v s="$step" '(NR - 1) % s == 0' | sed "s|^|$parent/|")
fi
[ $# -gt 0 ] || { echo "usage: $0 FILE... | --sample [N]" >&2; exit 2; }

echo "== rust: $# file(s)"
( cd "$root" && cargo build -q --example identity )
rs_bin="$root/target/debug/examples/identity"
# Output names come from the whole path (basenames collide across the
# suite: several `books.xml`), the same derivation as the Lisp side.
key() { printf '%s' "$1" | sed 's|^/||; s|/|__|g'; }
for f in "$@"; do
    n=$(key "$f")
    if "$rs_bin" "$f" > "$out/rs/$n.rs" 2> "$out/rs/$n.rs.error"; then
        rm -f "$out/rs/$n.rs.error"
    else
        rm -f "$out/rs/$n.rs"
    fi
done

echo "== lisp: loading the engine once"
( cd "$parent" && sbcl --non-interactive --load ~/quicklisp/setup.lisp \
      --load "$root/tools/identity-differential.lisp" --end-toplevel-options "$out/cl" "$@" ) \
    > "$out/lisp.log" 2>&1 || { echo "!! lisp side failed; see $out/lisp.log" >&2; tail -20 "$out/lisp.log" >&2; exit 1; }

same=0; diff_=0; rs_only=0; cl_only=0; both=0
for f in "$@"; do
    n=$(key "$f")
    r="$out/rs/$n.rs"; c="$out/cl/$n.cl"; l=${f#$parent/}
    if [ -f "$r" ] && [ -f "$c" ]; then
        if cmp -s "$r" "$c"; then same=$((same+1)); echo "SAME     $l"
        else diff_=$((diff_+1)); echo "DIFF     $l"; fi
    elif [ -f "$r" ]; then cl_only=$((cl_only+1)); echo "CL-REFUSED $l: $(head -c 120 "$out/cl/$n.cl.error" | tr '\n' ' ')"
    elif [ -f "$c" ]; then rs_only=$((rs_only+1)); echo "RS-REFUSED $l: $(head -c 120 "$out/rs/$n.rs.error" | tr '\n' ' ')"
    else both=$((both+1)); echo "BOTH-REFUSED $l"; fi
done
echo "== same $same  diff $diff_  rs-refused $rs_only  cl-refused $cl_only  both-refused $both  (texts in $out)"
[ "$diff_" -eq 0 ]
