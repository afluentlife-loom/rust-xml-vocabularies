#!/bin/sh
# The XForms trace replay (cl plan-0240, decision 402): the same scripts
# through the CL oracle (the FormModel of the parent's xforms/src) and
# through crates/xforms, compared line by line.
#
#   tools/xforms-trace.sh cl          # the Lisp side: corpus/xforms/cl/ rewritten
#   tools/xforms-trace.sh compare     # the Rust side against it (cargo test -p weft-xforms --test replay)
#
# The Lisp side needs the parent checkout one directory up. CL_SBCL, when
# set, is the command that runs sbcl there (a play worktree's pinned
# image: CL_SBCL="tools/play-worktree.sh sbcl NAME --dynamic-space-size 3072");
# CL_TREE, when set, is the CL checkout to run it in. Every NAME.form.xml,
# NAME.ir.xml and NAME.trace in corpus/xforms/cl/ is the CL side's: the
# Rust side reads the first two and compares its trace with the third.
# corpus/xforms/refusals/ is traced the same way into refusals/cl/: forms
# stage 1 refuses by name (crates/xforms/tests/refusals.rs), their CL
# trace the witness that the oracle runs them.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
tree=${CL_TREE:-$(cd "$root/.." && pwd)}
sbcl=${CL_SBCL:-sbcl --dynamic-space-size 3072}

case "${1:-}" in
  cl)
    ( cd "$tree" && $sbcl --non-interactive --load "$root/tools/xforms-trace.lisp" \
        --end-toplevel-options "$root/corpus/xforms/cl" "$root"/corpus/xforms/scripts/*.script )
    # stage 1's refusals (cl plan-0304, decision 462): the forms the oracle
    # runs and crates/xforms refuses at creation, the CL trace their witness
    ( cd "$tree" && $sbcl --non-interactive --load "$root/tools/xforms-trace.lisp" \
        --end-toplevel-options "$root/corpus/xforms/refusals/cl" "$root"/corpus/xforms/refusals/*.script )
    ;;
  compare)
    ( cd "$root" && CARGO_NET_OFFLINE=true cargo test -q -p weft-xforms --test replay )
    ;;
  *) echo "usage: $0 cl | compare" >&2; exit 2 ;;
esac
