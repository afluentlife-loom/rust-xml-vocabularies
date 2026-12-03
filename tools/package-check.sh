#!/bin/sh
# tools/package-check.sh — the published crates as crates.io would receive
# them, checked without publishing anything (cl plan-0724; David's decision
# 1243: every crate a consumer needs publishable, nothing published).
#
#   tools/package-check.sh           # package, scan, build each .crate alone
#   tools/package-check.sh --lists   # and print each package's file list
#
# THE SET is every workspace member whose manifest does not say `publish =
# false' (cargo metadata): the weft-* crates. The generated stylesheet crates
# and uniffi's binding generator are publish = false and no published crate
# depends on them.
#
# THREE STEPS, each refusing (exit 1) on any finding:
#
#  1. PACKAGE. `cargo package' of the whole set in ONE command: cargo packs
#     each crate and verifies it against a temporary local registry holding
#     the others, in dependency order (a crate packaged alone is refused while
#     the crates it depends on are not on crates.io). Any `warning:' in its
#     output refuses (a manifest without a repository, a lint in a package's
#     build) but one: `ignoring test X as tests/X.rs is not included in the
#     published package' — a target the include list leaves out, counted.
#
#  2. SCAN every file of every .crate. A file outside what a consumer builds
#     is refused: only Cargo.toml (and cargo's Cargo.toml.orig, Cargo.lock,
#     .cargo_vcs_info.json), README.md, LICENSE, LICENSE-UNICODE, NOTICE,
#     build.rs, src/ and examples/ — so no test data, no corpus, no export of
#     the CL engine's answers (an oracle) reaches a package. A text file
#     holding a home directory's path, a .local host or a private address, or
#     a build host by its name is refused (the rows of tools/fresh-snapshot.sh,
#     assembled from parts so that this file finds nothing in itself);
#     counts and paths only, no matched text printed.
#
#  3. BUILD each .crate from its own contents: all of them unpacked into a
#     scratch directory OUTSIDE the workspace, a [patch.crates-io] pointing
#     each weft-* dependency at the unpacked .crate beside it (never at
#     crates/), and each built offline — default features, and `xslt' where
#     the crate has it. A package that reads a file of the workspace (an
#     include_str! of ../../docs) builds in crates/ and is refused here.
#
# Nothing is published and crates.io is reached only by the index fetch
# `cargo package' makes. The scratch directory is deleted unless
# PACKAGE_CHECK_KEEP=1; PACKAGE_CHECK_DIRTY=1 packages uncommitted changes.
set -u
HERE=$(cd "$(dirname "$0")" && pwd -P); REPO=$(cd "$HERE/.." && pwd -P)
LISTS=; [ "${1:-}" = --lists ] && LISTS=1
# step 3 builds from other directories: a relative CARGO_HOME made absolute
case ${CARGO_HOME:-} in ''|/*) ;; *) CARGO_HOME=$(cd "$CARGO_HOME" && pwd -P) || exit 2; export CARGO_HOME;; esac
cd "$REPO" || exit 2
SET=$(cargo metadata --format-version 1 --no-deps | python3 -I -c '
import json, sys
m = json.load(sys.stdin)
ws = set(m["workspace_members"])
print(" ".join(p["name"] for p in m["packages"] if p["id"] in ws and p["publish"] != []))') || exit 2
[ -n "$SET" ] || { echo "package-check: no published crate"; exit 2; }
TMP=$(mktemp -d "${TMPDIR:-/tmp}/package-check.XXXXXX")
[ "${PACKAGE_CHECK_KEEP:-}" = 1 ] || trap 'rm -rf "$TMP"' EXIT
refused=0

# 1. package
args=; for c in $SET; do args="$args -p $c"; done
# cargo refuses uncommitted changes in a package; PACKAGE_CHECK_DIRTY=1 lets
# a check run before the commit (what is published is always a commit's)
[ "${PACKAGE_CHECK_DIRTY:-}" = 1 ] && args="$args --allow-dirty"
# shellcheck disable=SC2086
cargo package $args > "$TMP/package.log" 2>&1; rc=$?
# the one warning named: a test, example or bench target the include list
# leaves out (cargo drops it from the published manifest) — the list working
IGNORED='^warning: ignoring (test|example|bench) `[^`]*` as `[^`]*` is not included in the published package$'
ignored=$(grep -cE "$IGNORED" "$TMP/package.log")
grep '^warning' "$TMP/package.log" | grep -vE "$IGNORED" > "$TMP/warnings"
warnings=$(wc -l < "$TMP/warnings" | tr -d ' ')
echo "package: $(echo $SET | wc -w | tr -d ' ') crates, exit $rc, $warnings warnings ($ignored targets left out by the include lists)"
[ "$rc" -eq 0 ] || { grep -E -A6 '^error' "$TMP/package.log" | head -30; exit 1; }
[ "$warnings" -eq 0 ] || { head -20 "$TMP/warnings"; refused=1; }
PKG=$REPO/target/package

# 2. scan
U='/Us''ers'; H='/ho''me'; P='~/pl''ay/'; NAMES='m''4|M''4|M''5|the In''tel'
for c in $SET; do
  crate=$PKG/$(cargo pkgid -p "$c" | sed 's/.*[#@]//; s/^/'"$c"'-/').crate
  [ -f "$crate" ] || { echo "package-check: no $crate"; exit 2; }
  printf '%s\n' "$crate" >> "$TMP/crates"
  mkdir -p "$TMP/unpacked"; tar -xzf "$crate" -C "$TMP/unpacked" || exit 2
done
( cd "$TMP/unpacked" && find . -type f | sed 's|^\./||' | sort ) > "$TMP/files"
[ -n "$LISTS" ] && sed 's|^\([^/]*\)/|\1  |' "$TMP/files"
U="$U" H="$H" P="$P" NAMES="$NAMES" ROOT="$TMP/unpacked" perl -e '
  use strict; my (%where, $n);
  my %row = ("home-path" => qr{(?:$ENV{U}|$ENV{H})/[a-z][a-z0-9_-]+|\Q$ENV{P}\E},
             "lan-host" => qr{\b(?:m[0-9]|intel|mbp)[a-z0-9-]*\.local\b|\b192\.168\.[0-9]+\.[0-9]+\b},
             "host-by-name" => qr{\b(?:$ENV{NAMES})\b});
  my $ship = qr{^[^/]+/(?:Cargo\.toml|Cargo\.toml\.orig|Cargo\.lock|\.cargo_vcs_info\.json|README\.md|LICENSE|LICENSE-UNICODE|NOTICE|build\.rs|src/.+|examples/.+)$};
  open my $F, "<", $ARGV[0] or die; while (my $f = <$F>) { chomp $f; $n++;
    if ($f !~ $ship) { $where{"not-shipped"}{$f}++; next }
    my $p = "$ENV{ROOT}/$f"; next unless -T $p; open my $T, "<", $p or die;
    while (my $l = <$T>) { for my $k (sort keys %row) { my @m = ($l =~ /$row{$k}/g); $where{$k}{"$f:$."} += @m if @m } } close $T }
  my $bad = 0;
  for my $k ("not-shipped", sort keys %row) { my @w = sort keys %{$where{$k} // {}}; $bad += @w;
    printf "scan %-12s %d\n", $k, scalar @w; print "  $_\n" for @w[0 .. ($#w < 19 ? $#w : 19)]; print "  ...\n" if @w > 20 }
  printf "scan: %d files\n", $n; exit($bad ? 1 : 0)' "$TMP/files" || refused=1

# 3. build each .crate alone
mkdir -p "$TMP/unpacked/.cargo"
{ echo "[patch.crates-io]"; for d in "$TMP"/unpacked/*/; do d=${d%/}; n=$(basename "$d"); echo "${n%-*} = { path = \"$d\" }"; done; } > "$TMP/unpacked/.cargo/config.toml"
for d in "$TMP"/unpacked/*/; do
  d=${d%/}; n=$(basename "$d")
  ( cd "$d" && cargo build --offline --target-dir "$TMP/target" ) > "$TMP/$n.log" 2>&1; b=$?
  x=-; if grep -q '^xslt = ' "$d/Cargo.toml"; then
    ( cd "$d" && cargo build --offline --features xslt --target-dir "$TMP/target" ) >> "$TMP/$n.log" 2>&1; x=$?; fi
  printf 'build %-26s default %s  xslt %s\n' "$n" "$b" "$x"
  case $b$x in 0-|00) ;; *) grep -E '^error' -A4 "$TMP/$n.log" | head -12; refused=1;; esac
done

if [ "$refused" -ne 0 ]; then echo "package-check: REFUSED"; exit 1; fi
echo "package-check: clean — $(wc -l < "$TMP/crates" | tr -d ' ') .crate files packaged, scanned and built alone; nothing published"
