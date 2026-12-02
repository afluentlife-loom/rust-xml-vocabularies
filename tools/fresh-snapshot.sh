#!/bin/sh
# tools/fresh-snapshot.sh — the tree at a commit as a NEW repository with no
# history, scanned, and refused on any finding (cl plan-0655; David's
# decision 1107: a public repository, if and when David publishes one,
# starts from a fresh snapshot, never from this repository's history, which
# is not rewritten).
#
#   tools/fresh-snapshot.sh [COMMIT] [DEST]
#
#   COMMIT  default HEAD; the tree exported is `git archive COMMIT' (tracked
#           files only: nothing ignored, nothing uncommitted) less the paths
#           tools/fresh-snapshot.exclude names
#   DEST    a directory that does not exist yet; default a fresh one under
#           $TMPDIR. It becomes a git repository with ONE commit and no
#           remote. The source repository is only read.
#
# THE COMMIT carries no identity of the source repository's (cl plan-0662,
# decision 1126): its author and committer are a NAME with an empty address
# ($FRESH_SNAPSHOT_AUTHOR, default `snapshot'; refused if it holds an @ or an
# angle bracket), its message is fixed, and the whole commit object is
# scanned with the files.
#
# THE SCAN is the readiness audit's (cl plan-0648 instruments/hygiene.sh),
# over the snapshot's files and its one commit, counts and kinds only — no
# matched text is ever printed. Rows: home-path (a home directory's path),
# lan-host (a .local host or a private address), host-by-name (the build
# hosts by their names), host-url (a hosting service's organisation or
# account: the CL tree's tools/home-url-scan.sh pattern), author-email (an
# address the source repository's authors commit under), other-email, token,
# private-key, assigned-secret, client (the names of client work) and
# private-narrative (the CL tree's private narratives by name). The patterns
# that are themselves names are assembled from parts below, so this file
# finds nothing in itself.
#
# THREE LISTS clear findings, ROW BY ROW and never by a pattern's being
# loosened (cl plan-0662, decision 1126):
#   tools/fresh-snapshot.exclude   PATH TAB WHY — a tracked file or directory
#       that does not ship (development records, measurement logs, notes);
#       it is left out of the archive, so it is not in the snapshot at all.
#       !FILE TAB WHY keeps one tracked file under an excluded directory
#       that a shipped build or test reads (a test's oracle in a record).
#   tools/fresh-snapshot.fixtures  FILE TAB ROW TAB PERL-REGEX TAB WHY — a
#       test input that must hold an address or a host (W3C / QT test data,
#       an RFC's or a reserved domain's examples): a ROW hit in that one FILE
#       that the REGEX matches whole is allowed. An address or host of ours
#       is rewritten, never allowed here; author-email is never a fixture.
#   tools/fresh-snapshot.allow     ROW TAB PERL-REGEX TAB WHY — a hit in any
#       file: only a third-party source that IS the source (a registry, a
#       dependency's repository), never this project's own home.
# An exclude or fixture row that clears nothing (no such tracked path or
# file, no reason, no hit; a kept file no exclude row covers) is STALE and refuses the snapshot, so a row cannot
# outlive what it was written for.
#
# REFUSED, exit 1, the snapshot deleted, when any row counts a hit that the
# lists do not clear or a list row is stale; otherwise exit 0 and the
# snapshot's path. FRESH_SNAPSHOT_CENSUS=FILE also writes ROW TAB HITS TAB
# PATH for every file with an uncleared hit (paths and counts, no matched
# text). Nothing is pushed, no remote is added, nothing is published.
set -u
HERE=$(cd "$(dirname "$0")" && pwd -P); REPO=$(cd "$HERE/.." && pwd -P)
COMMIT=${1:-HEAD}; DEST=${2:-}
AUTHOR=${FRESH_SNAPSHOT_AUTHOR:-snapshot}
case $AUTHOR in *[@\<\>]*) echo "fresh-snapshot: the author is a name with no address"; exit 2;; esac
sha=$(git -C "$REPO" rev-parse --verify --quiet "$COMMIT^{commit}") || { echo "fresh-snapshot: no commit $COMMIT"; exit 2; }
short=$(git -C "$REPO" rev-parse --short "$sha")
[ -n "$DEST" ] || DEST=$(mktemp -d "${TMPDIR:-/tmp}/fresh-snapshot.XXXXXX")/$(basename "$REPO")
[ -e "$DEST" ] && [ -n "$(ls -A "$DEST" 2>/dev/null)" ] && { echo "fresh-snapshot: $DEST exists and is not empty"; exit 2; }
mkdir -p "$DEST" || exit 2
before=$(git -C "$REPO" rev-parse HEAD; git -C "$REPO" status --porcelain | wc -l)

TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
EXCLUDE="$HERE/fresh-snapshot.exclude"; [ -f "$EXCLUDE" ] || EXCLUDE=/dev/null
FIXTURES="$HERE/fresh-snapshot.fixtures"; [ -f "$FIXTURES" ] || FIXTURES=/dev/null
ALLOW="$HERE/fresh-snapshot.allow"; [ -f "$ALLOW" ] || ALLOW=/dev/null
# the exclude rows: each a tracked path at COMMIT with a reason, or stale;
# a kept file (!FILE) one tracked file under an excluded directory
set -- "$sha" --; stale=0; excluded=0; : > "$TMP/dirs"; : > "$TMP/keep"
while IFS='	' read -r path why; do
  case $path in ''|\#*) continue;; esac
  keep=; case $path in !*) keep=1; path=${path#!};; esac
  case $path in /*|*..*|*[*?[]*) n=0;; *) n=$(git -C "$REPO" ls-tree -r --name-only "$sha" -- "$path" | wc -l | tr -d ' ');; esac
  if [ "$n" -eq 0 ] || [ -z "${why:-}" ]; then stale=$((stale + 1)); continue; fi
  if [ -n "$keep" ]; then
    [ "$(git -C "$REPO" ls-tree -r --name-only "$sha" -- "$path")" = "$path" ] || { stale=$((stale + 1)); continue; }
    printf '%s\n' "$path" >> "$TMP/keep"; continue
  fi
  excluded=$((excluded + n)); printf '%s/\n' "${path%/}" >> "$TMP/dirs"; set -- "$@" ":(exclude,literal)${path%/}"
done < "$EXCLUDE"
kept=0
while read -r path; do
  covered=; while read -r d; do case $path in "$d"*) covered=1;; esac; done < "$TMP/dirs"
  [ -n "$covered" ] || { stale=$((stale + 1)); continue; }
  printf '%s\n' "$path" >> "$TMP/kept"; kept=$((kept + 1))
done < "$TMP/keep"
excluded=$((excluded - kept))
git -C "$REPO" archive "$@" . | tar -x -C "$DEST" || { echo "fresh-snapshot: git archive failed"; exit 2; }
if [ "$kept" -gt 0 ]; then
  tr '\n' '\0' < "$TMP/kept" | xargs -0 git -C "$REPO" archive "$sha" -- | tar -x -C "$DEST" || { echo "fresh-snapshot: git archive failed"; exit 2; }
fi
git -C "$DEST" init -q && git -C "$DEST" add -A || exit 2
GIT_AUTHOR_NAME=$AUTHOR GIT_AUTHOR_EMAIL= GIT_COMMITTER_NAME=$AUTHOR GIT_COMMITTER_EMAIL= \
  git -C "$DEST" -c user.useConfigOnly=false -c commit.gpgsign=false commit -q -m "A snapshot of the tree, without its history" || exit 2

git -C "$REPO" log --all --format=%ae | sort -u | grep -v -i noreply > "$TMP/authors"
# the patterns, the names among them assembled from parts
U='/Us''ers'; H='/ho''me'; P='~/pl''ay/'
NAMES_HOST='\b(?:m''4|M''4|M''5|the In''tel)\b'
LOOM='afluent''life-loom'; CLICKR='clic''kr'
CL1='ca''sa'; CL2='cl-word-''transform'; CL3='word-''transform'
N1='client-delivery-''compiler'; N2='rust-kernel-''skeleton-20'
KEY='-----BEG''IN [A-Z ]*PRIV''ATE KEY-----'
cat > "$TMP/rows" <<ROWS
home-path	(?:$U|$H)/[a-z][a-z0-9_-]+|$P
lan-host	\b(?:m[0-9]|intel|mbp)[a-z0-9-]*\.local\b|\b192\.168\.[0-9]+\.[0-9]+\b
host-by-name	$NAMES_HOST
host-url	(?:https?://)?(?:[a-z0-9-]+\.)?github\.com/[A-Za-z0-9_.-]+|raw\.githubusercontent\.com/[A-Za-z0-9_.-]+|gitlab\.[a-z]+(?:/[A-Za-z0-9_.-]+)?|bitbucket\.org/[A-Za-z0-9_.-]+|codeberg\.org/[A-Za-z0-9_.-]+|git\.sr\.ht/~[A-Za-z0-9_.-]+|\b$CLICKR/[A-Za-z0-9_.-]*|$LOOM|git@[A-Za-z0-9.-]
email	[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}
token	\b(?:AKIA[0-9A-Z]{16}|ghp_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{22,}|xox[baprs]-[A-Za-z0-9-]{10,}|sk-(?:ant-)?[A-Za-z0-9_-]{32,}|glpat-[A-Za-z0-9_-]{20})\b
private-key	$KEY
assigned-secret	(?i:\b(?:password|passwd|secret|api[_-]?key|auth[_-]?token)\b\s*[:=]\s*["'][^"'\s]{8,}["'])
client	(?i:\b$CL1\b|$CL2|\b$CL3\b)
private-narrative	$N1|$N2
ROWS
git -C "$DEST" ls-files -z > "$TMP/files"
git -C "$DEST" cat-file commit HEAD > "$TMP/message"
AUTHORS="$TMP/authors" DEST="$DEST" CENSUS="${FRESH_SNAPSHOT_CENSUS:-}" STALE="$stale" EXCLUDED="$excluded" perl -e '
  use strict; my (@rows, %re, @allow, @fix, %hits, %files, %allowed, %fixed);
  open my $R, "<", $ARGV[0] or die; while (<$R>) { chomp; my ($n, $p) = split /\t/, $_, 2; push @rows, $n; $re{$n} = qr/$p/ } close $R;
  open my $L, "<", $ARGV[1] or die; while (<$L>) { chomp; next if /^#/ || !/\S/; my ($n, $p) = split /\t/; push @allow, [$n, qr/$p/] } close $L;
  my $stale = $ENV{STALE};
  open my $X, "<", $ARGV[4] or die; while (<$X>) { chomp; next if /^#/ || !/\S/; my ($f, $n, $p, $why) = split /\t/;
    if (!defined $why || $why !~ /\S/ || !exists $re{$n eq "other-email" ? "email" : $n} || $f =~ m{(?:^/|/$|\.\.|[*?\[])}) { $stale++; next }
    push @fix, { file => $f, row => $n, re => qr/^(?:$p)$/, used => 0 } } close $X;
  open my $A, "<", $ENV{AUTHORS}; my %author = map { chomp; (lc $_, 1) } <$A>; close $A;
  sub ok { my ($row, $hit) = @_; for my $a (@allow) { return 1 if $a->[0] eq $row && $hit =~ $a->[1] } 0 }
  sub fixture { my ($row, $hit, $file) = @_; for my $x (@fix) { if ($x->{file} eq $file && $x->{row} eq $row && $hit =~ $x->{re}) { $x->{used}++; return 1 } } 0 }
  sub count { my ($line, $file) = @_;
    for my $n (@rows) { my @m = ($line =~ /($re{$n})/g); next unless @m;
      for my $h (@m) { my $k = $n;
        if ($n eq "email") { $k = $author{lc $h} ? "author-email" : ($h =~ /noreply|\@invalid$/i ? "noreply-email" : "other-email") }
        if (fixture($k, $h, $file)) { $fixed{$k}++; next }
        if (ok($k, $h)) { $allowed{$k}++; next }
        $hits{$k}++; $files{$k}{$file}++ } } }
  local $/ = "\0"; open my $F, "<", $ARGV[2]; my @files = <$F>; chomp @files; close $F; local $/ = "\n";
  for my $file (@files) { my $p = "$ENV{DEST}/$file"; next unless -f $p && !-l $p && -T $p; open my $T, "<", $p or next; while (my $l = <$T>) { count($l, $file) } close $T }
  open my $M, "<", $ARGV[3]; while (my $l = <$M>) { count($l, "(the commit)") } close $M;
  $stale += grep { !$_->{used} } @fix;
  my @out = map { $_ eq "email" ? ("author-email", "other-email") : ($_) } @rows;
  printf "%-18s %8s %7s %8s %8s\n", "row", "hits", "files", "allowed", "fixture";
  my $refused = $stale ? 1 : 0;
  for my $k (@out) { my $n = $hits{$k} // 0; $refused++ if $n; printf "%-18s %8d %7d %8d %8d\n", $k, $n, scalar(keys %{$files{$k} // {}}), $allowed{$k} // 0, $fixed{$k} // 0 }
  for my $k (grep { $hits{$_} } @out) { my %x; $x{ ($_ =~ m{^([^/]+/)} ? $1 : "./") }++ for keys %{$files{$k}}; print "where $k: ", join(", ", map { "$_ $x{$_}" } sort keys %x), "\n" }
  printf "lists: %d tracked files excluded, %d fixture rows, %d stale list rows\n", $ENV{EXCLUDED}, scalar(@fix), $stale;
  if ($ENV{CENSUS} ne "") { open my $C, ">", $ENV{CENSUS} or die;
    for my $k (@out) { for my $f (sort keys %{$files{$k} // {}}) { print $C "$k\t$files{$k}{$f}\t$f\n" } } close $C }
  exit($refused ? 1 : 0);
' "$TMP/rows" "$ALLOW" "$TMP/files" "$TMP/message" "$FIXTURES"; rc=$?
after=$(git -C "$REPO" rev-parse HEAD; git -C "$REPO" status --porcelain | wc -l)
[ "$before" = "$after" ] || echo "fresh-snapshot: THE SOURCE REPOSITORY CHANGED during the run"
echo "snapshot of $short: $(git -C "$DEST" rev-list --count HEAD) commit, $(git -C "$DEST" ls-files | wc -l | tr -d ' ') files, remotes: $(git -C "$DEST" remote | wc -l | tr -d ' ')"
if [ $rc -ne 0 ]; then
  rm -rf "$DEST"
  echo "fresh-snapshot: REFUSED — the rows above count findings or a list row is stale; the snapshot is deleted"
  exit 1
fi
echo "fresh-snapshot: clean — $DEST (one commit, no remote; nothing pushed)"
