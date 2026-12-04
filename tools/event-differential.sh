#!/bin/sh
# The event differential (cl plan-0730, decision 1253): the CL engine's
# structured result events over corpus/events, recorded as the oracle
# corpus/events/cl-events.txt, then the port's held to them.
#
#   tools/event-differential.sh
#
# The Lisp side needs the parent checkout one directory up (ASDF resolves
# the system from ~/quicklisp/local-projects), as tools/identity-
# differential.sh's does; a host that pins its image sets EVENTS_CORPUS and
# EVENTS_OUT and loads tools/event-differential.lisp itself. The Rust side
# is crates/xpath-ir/tests/events_cl_0730.rs, which reads the oracle.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
parent=$(cd "$root/.." && pwd)

echo "== lisp: the CL engine's events over corpus/events"
( cd "$parent" && sbcl --non-interactive --load ~/quicklisp/setup.lisp \
      --load "$root/tools/event-differential.lisp" --end-toplevel-options \
      "$root/corpus/events" "$root/corpus/events/cl-events.txt" ) \
    | grep "^event-differential:" || { echo "!! lisp side failed" >&2; exit 1; }

echo "== rust: the port's events held to them"
( cd "$root" && cargo test -q -p weft-xpath-ir --features xslt --test events_cl_0730 )
