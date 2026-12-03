#!/bin/sh
# tools/citations.sh — are the sections this port cites there? (cl plan-0716,
# decision 1226.) Development time only, like the generators: no build and no
# test of the port needs it, Lisp or the engine.
#
#   tools/citations.sh [check] [ENGINE]   every citation judged; docs/citations.tsv
#                                         must be what the sources cite now
#   tools/citations.sh write [ENGINE]     write docs/citations.tsv
#   tools/citations.sh report [ENGINE]    every citation that does not resolve
#
# ENGINE (or $CL_XML_VOCABULARIES) is a git checkout of cl-xml-vocabularies, at
# any commit: the engine is read from the commit tools/citations.tsv pins,
# unpacked once into the cache, never from the checkout's files. The judge is
# the engine's own (its tools/port-citations.lisp), over its copies of the W3C
# specifications; the port's sources are read as text.
#
# RED: a citation that names a section or an anchor its document does not have,
# or quotes a title that is not there; a 4.0 draft cited by a number, which the
# next draft moves; a number that names no document. Each is printed with its
# file and line. `write' refuses them too: a citation is repaired, or its row is
# written by hand where a reader will ask why. A table that is not the sources'
# is stale, and RED; then `write'.
#
# SBCL is the command that starts an image able to load the engine's
# dependencies; the default has Quicklisp at ~/quicklisp.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd -P)
mode=check
case "${1:-}" in check|write|report) mode=$1; shift ;; esac
engine=${1:-${CL_XML_VOCABULARIES:-}}
[ -n "$engine" ] || { sed -n '2,12p' "$0" >&2; exit 2; }
pin=$(awk -F'\t' '$1 == "engine" { print $2 }' "$here/tools/citations.tsv")
git -C "$engine" cat-file -e "$pin^{commit}" 2>/dev/null ||
  { echo "citations: $engine has no commit $pin, which tools/citations.tsv pins" >&2; exit 2; }
cache=${XDG_CACHE_HOME:-$HOME/.cache}/cl-xml-vocabularies-at/$pin
if [ ! -d "$cache" ]; then
  echo "citations: unpacking the engine at $pin, once; its first load compiles it" >&2
  mkdir -p "$(dirname "$cache")"
  new=$(mktemp -d "$(dirname "$cache")/new.XXXXXX")
  trap 'rm -rf "$new"' EXIT
  git -C "$engine" archive "$pin" -- '*.asd' src tools data specs docs object-xml scxml xforms test/harness.lisp | tar -xf - -C "$new"
  mv "$new" "$cache"
  trap - EXIT
fi
: "${SBCL:=sbcl --dynamic-space-size 3072 --non-interactive --no-userinit --load $HOME/quicklisp/setup.lisp}"
log=$(mktemp); trap 'rm -f "$log"' EXIT
cd "$cache"
status=0
CL_SOURCE_REGISTRY="$cache/:" $SBCL \
  --eval "(assert (equal (truename \"$cache/\") (asdf:system-source-directory \"cl-xml-vocabularies\")))" \
  --load tools/port-citations.lisp --eval '(terpri)' --eval '(princ "CITATIONS")' --eval '(terpri)' \
  --eval '(port-citations:main)' --end-toplevel-options "$mode" "$here" > "$log" 2>&1 || status=$?
if grep -aq '^CITATIONS' "$log"; then sed '1,/^CITATIONS/d' "$log"; else grep -av "^;\|^$\|^[0-9]*: \|^WARNING: " "$log" | tail -20 >&2; echo "citations: the engine did not load (SBCL is: $SBCL)" >&2; status=2; fi
[ $status = 0 ] && echo "citations ($mode): ok" || echo "citations ($mode): RED" 
exit $status
