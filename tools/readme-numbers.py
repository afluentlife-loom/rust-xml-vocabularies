#!/usr/bin/env python3
"""tools/readme-numbers.py — README.md's conformance numbers, written from the
port's FLOORS (cl plan-0655; decision 1105): each number is the minimum a
test holds the port to — raised when the port passes more, never lowered —
read from the test that holds it, so the README cannot claim more than the
tests do, nor go stale beside them.

    python3 -I tools/readme-numbers.py          # rewrite them in README.md
    python3 -I tools/readme-numbers.py check    # exit 1 when README.md's are not these

Two parts, each the lines between a pair of marker comments: the sentence in
the first screen (`<!-- headline -->' ... `<!-- /headline -->') and the table
(`<!-- numbers -->' ... `<!-- /numbers -->'). tools/green.sh runs the check
in every tier (cl plan-0710: until then nothing did, and four of the table's
six rows had gone stale). Python's standard library only.
"""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PARTS = ("headline", "numbers")


def floor(path, pattern, after=None):
    """The integer PATTERN matches in PATH (after the line matching AFTER,
    when given) and its line: the floor a test holds."""
    seen = after is None
    for n, line in enumerate(open(os.path.join(ROOT, path), encoding="utf-8"), 1):
        if not seen:
            seen = re.search(after, line) is not None
            continue
        m = re.search(pattern, line)
        if m:
            return int(re.sub("[_,]", "", m.group(1))), "%s:%d" % (path, n)
    sys.exit("readme-numbers: no %r in %s" % (pattern, path))


def cases(path):
    return len(json.load(open(os.path.join(ROOT, path), encoding="utf-8"))["cases"])


def ratchet(oracle, metric):
    for n, line in enumerate(open(os.path.join(ROOT, "docs/xslt-ratchet.tsv"), encoding="utf-8"), 1):
        f = line.rstrip("\n").split("\t")
        if f[:3] == [oracle, "TOTAL", metric]:
            return int(f[3]), "docs/xslt-ratchet.tsv:%d" % n
    sys.exit("readme-numbers: no %s TOTAL %s in docs/xslt-ratchet.tsv" % (oracle, metric))


def n(v):
    return "{:,}".format(v)


def engine_passes():
    """The XSLT 3.0 cases the engine passes, as ADMISSION.md records the pinned
    answers' (cl plan-0601)."""
    return floor("ADMISSION.md", r"CL's ([\d,]+) passes agreed")[0]


def parts():
    uni = cases("crates/xpath-ir/tests/data/qt3-universe.json")
    hand = cases("crates/xpath-ir/tests/data/qt3-cases.json")
    u, us = floor("crates/xpath-ir/tests/universe.rs", r"PASS_FLOOR: usize = (\d+)", r'cfg\(feature = "xslt"\)')
    h, hs = floor("crates/xpath-ir/tests/differential.rs", r"PASS_FLOOR: usize = (\d+)")
    x, xs = floor("crates/xpath-ir/tests/xquery_cases.rs", r"PASS_FLOOR: usize = (\d+)", r'cfg\(feature = "xslt"\)')
    xt, xts = floor("crates/xpath-ir/tests/xquery_cases.rs", r"The file's cases: [\d,]+ until \S+ \S+, ([\d,]+) since")
    passes, ps = ratchet("cl", "passes")
    same, ss = ratchet("cl", "same")
    swift, sws = ratchet("swift", "same")
    rows = [
        ("XPath 3.1: the QT3 cases the reference engine passes on the XPath route (no schema)",
         "%s of %s" % (n(u), n(uni)), us),
        ("XPath 3.1: a hand-picked list of those, every case checked against the reference engine's answer",
         "%s of %s" % (n(h), n(hand)), hs),
        ("XQuery 3.1: the QT3 XQuery cases the reference engine passes (their export is not in the repository)",
         "%s of %s" % (n(x), n(xt)), xs),
        ("XSLT 3.0: the W3C suite's cases the reference engine passes where this port's answer agrees",
         "%s of %s" % (n(passes), n(engine_passes())), ps),
        ("XSLT 3.0: W3C suite cases whose output is byte-identical to the reference engine's",
         n(same), ss),
        ("XSLT 3.0: W3C suite cases byte-identical to the Swift port's output",
         n(swift), sws),
    ]
    out = ["| what is measured | floor | held by |", "|---|---:|---|"]
    out += ["| %s | %s | `%s` |" % r for r in rows]
    headline = ("Measured on the W3C test cases that engine passes, weft passes %s of %s for\n"
                "XPath 3.1 and %s of %s for XQuery 3.1, and agrees with it on %s of\n"
                "%s (%d%%) for XSLT 3.0: the XSLT is the least complete part\n"
                "([Conformance, measured](#conformance-measured))." % (n(u), n(uni), n(x), n(xt), n(passes), n(engine_passes()), 100 * passes // engine_passes()))
    return {"headline": headline, "numbers": "\n".join(out)}


def main():
    path = os.path.join(ROOT, "README.md")
    text = fresh = open(path, encoding="utf-8").read()
    written = parts()
    for part in PARTS:
        begin, end = "<!-- %s -->" % part, "<!-- /%s -->" % part
        b, e = fresh.index(begin) + len(begin), fresh.index(end)
        fresh = fresh[:b] + "\n" + written[part] + "\n" + fresh[e:]
    if len(sys.argv) > 1 and sys.argv[1] == "check":
        if fresh != text:
            sys.exit("readme-numbers: README.md's numbers are not the floors' (python3 -I tools/readme-numbers.py)")
        print("readme-numbers: README.md's numbers are the floors'")
        return
    if fresh != text:
        open(path, "w", encoding="utf-8").write(fresh)
    print(written["headline"] + "\n\n" + written["numbers"])


if __name__ == "__main__":
    main()
