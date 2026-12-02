#!/usr/bin/perl
# tools/tree-peak.sh CMD [ARG ...] — run CMD and report the peak memory of
# its whole PROCESS TREE (cl plan-0056 S1): every 0.5 s the RSS of CMD and
# of every descendant (ps -A -o pid,ppid,rss,comm, the tree walked from
# CMD's pid) is summed, and the largest sum is reported with the largest
# single process and the wall time, on stderr after CMD's own output:
#
#   tree-peak: 7412 MB tree (11 rustc at the peak), 812 MB one process (rustc), 143 s, rc 0
#
# Why not /usr/bin/time -l: its "maximum resident set size" is the largest
# ONE process among the children, not the sum of those running at once,
# and cargo runs up to one rustc per core. A 0.5 s sample can miss a spike
# shorter than that; the generated crates' rustc processes run for tens of
# seconds. TREE_PEAK_LOG=FILE also writes every sample (seconds, tree MB,
# rustc count, each rustc's MB, every other process over 50 MB).
use strict;
use warnings;
use POSIX ":sys_wait_h";
use Time::HiRes qw(time sleep);

@ARGV or die "usage: $0 CMD [ARG ...]\n";
my $t0 = time;
my $pid = fork() // die "fork: $!";
if ($pid == 0) { exec @ARGV or die "exec $ARGV[0]: $!\n" }
my ($peak, $peak_n, $one, $one_comm) = (0, 0, 0, "");
my $log;
if ($ENV{TREE_PEAK_LOG}) { open $log, ">", $ENV{TREE_PEAK_LOG} or die "$ENV{TREE_PEAK_LOG}: $!" }
my $rc;
while (1) {
    my $w = waitpid($pid, WNOHANG);
    if ($w == $pid) { $rc = $? >> 8; last }
    my (%parent, %rss, %comm);
    for (`ps -A -o pid=,ppid=,rss=,comm=`) {
        my ($p, $pp, $r, $c) = /^\s*(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/ or next;
        ($parent{$p}, $rss{$p}, $comm{$p}) = ($pp, $r, $c);
    }
    my %in = ($pid => 1);
    my $grew = 1;
    while ($grew) {
        $grew = 0;
        for my $p (keys %parent) {
            if (!$in{$p} && $in{$parent{$p}}) { $in{$p} = 1; $grew = 1 }
        }
    }
    my ($sum, $n, @each, @other) = (0, 0);
    for my $p (keys %in) {
        next unless defined $rss{$p};
        $sum += $rss{$p};
        (my $base = $comm{$p}) =~ s{.*/}{};
        if ($base eq "rustc") { $n++; push @each, int($rss{$p} / 1024) }
        elsif ($rss{$p} > 51200) { push @other, "$base=" . int($rss{$p} / 1024) }
        if ($rss{$p} > $one) { $one = $rss{$p}; $one_comm = $base }
    }
    printf $log "%.1f\t%d\t%d\t%s\t%s\n", time - $t0, $sum / 1024, $n, join(",", sort { $b <=> $a } @each), join(",", @other) if $log;
    if ($sum > $peak) { $peak = $sum; $peak_n = $n }
    sleep 0.5;
}
printf STDERR "tree-peak: %d MB tree (%d rustc at the peak), %d MB one process (%s), %d s, rc %d\n",
    $peak / 1024, $peak_n, $one / 1024, $one_comm, time - $t0, $rc;
exit $rc;
