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

And the PERFORMANCE numbers (cl plan-0729, decision 1252), written from one
RECORDED RUN alone, docs/xt-speedo-run.tsv (cl plan-0729's record.py over the
four-engine harness's tables: each XT-Speedo case's verdict, end-to-end time
and stages on each engine, the run's provenance its first line): README.md's
`performance' part, and docs/performance.md's `comparison' and `not-in-table'.
A ratio is a time over Saxon-HE 13.0's for the same case, each floored at
0.1 ms as the harness floors it; a mean is the geometric mean over the cases
all four engines ran correctly.
"""
import json
import math
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PARTS = {"README.md": ("headline", "numbers", "performance"),
         "docs/performance.md": ("comparison", "not-in-table")}
RUN = "docs/xt-speedo-run.tsv"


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


def recorded_run():
    """RUN's provenance (a dict of its first line's KEY=VALUE pairs) and its
    rows (dicts by the header's columns)."""
    lines = open(os.path.join(ROOT, RUN), encoding="utf-8").read().splitlines()
    prov = dict(kv.split("=", 1) for kv in lines[0].lstrip("# ").split("; "))
    head = lines[1].split("\t")
    return prov, [dict(zip(head, l.split("\t"))) for l in lines[2:] if l]


def gm(xs):
    return math.exp(sum(math.log(x) for x in xs) / len(xs))


def ratios(rows, num, den):
    """Each row's NUM over DEN (functions of a row), floored at 0.1 ms."""
    return [max(num(r), 0.1) / max(den(r), 0.1) for r in rows]


def performance():
    """The performance parts, from the recorded run alone."""
    prov, rows = recorded_run()
    ok = lambda r: all(r[e] == "success" for e in ("cl", "saxonc", "saxonj", "port"))
    agreed = [r for r in rows if ok(r)]
    f = lambda col: (lambda r: float(r[col]))
    sj = f("saxonj_ms")
    port = ratios(agreed, f("port_ms"), sj)
    by = {e: ratios(agreed, f(e + "_ms"), sj) for e in ("port", "saxonc", "cl")}
    fails = sum(r["port"] == "failure" for r in rows)
    wrong = sum(r["port"] == "wrong-answer" for r in rows)
    declined = sum(r["declined"] != "-" for r in rows)
    r = gm(port)
    word = "less" if r < 1 else "more"
    readme = ("The benchmark is Saxonica's XT-Speedo, %d XSLT cases. The port fails %d of\n"
              "them and gets %d wrong; %d of them use the XSLT 3.0 drafts' map syntax, which\n"
              "it declines ([Not supported](#not-supported)) and Saxon-HE 13.0 refuses too.\n"
              "Over the %d that this port, the Common Lisp engine, Saxon-HE 13.0 (on OpenJDK\n"
              "%s) and SaxonC-HE %s all ran correctly, the port took **%d%% %s time than\n"
              "Saxon-HE 13.0**: %.3f of it, as the geometric mean of the %d ratios, end to\n"
              "end (compile, parse, transform, serialize). It was faster on %d cases and\n"
              "slower on %d." % (len(rows), fails, wrong, declined, len(agreed), prov["jdk"], prov["saxonc"],
                                 round(abs(1 - r) * 100), word, r, len(agreed),
                                 sum(x < 1 for x in port), sum(x > 1 for x in port)))
    table = ["| engine | end to end | faster than Saxon-HE 13.0 on | slower on |", "|---|---:|---:|---:|"]
    names = {"port": "this port, commit `%s`" % prov["port"], "saxonc": "SaxonC-HE %s" % prov["saxonc"],
             "cl": "cl-xml-vocabularies, commit `%s`" % prov["cl"]}
    for e in ("port", "saxonj", "saxonc", "cl"):
        if e == "saxonj":
            table.append("| Saxon-HE 13.0 on OpenJDK %s | 1 | | |" % prov["jdk"])
            continue
        xs = by[e]
        table.append("| %s | %.3f | %d | %d |" % (names[e], gm(xs), sum(x < 1 for x in xs), sum(x > 1 for x in xs)))
    stage = lambda num, den: gm(ratios(agreed, num, den))
    stages = ["| stage | this port / Saxon-HE 13.0 |", "|---|---:|",
              "| compile the stylesheet | %.3f |" % stage(f("port_compile"), f("saxonj_compile")),
              "| parse the source | %.3f |" % stage(f("port_parse"), f("saxonj_parse")),
              "| transform and serialize | %.3f |" % stage(lambda r: float(r["port_transform"]) + float(r["port_serialise"]),
                                                       f("saxonj_transform_serialise"))]
    comparison = ("Saxonica's [XT-Speedo](https://github.com/Saxonica/XT-Speedo) benchmark, at\n"
                  "commit `5465a748`: %d XSLT cases, most of them small. Four engines on one\n"
                  "machine (%s); the table is over the **%d cases that all four ran\n"
                  "correctly**.\n\n"
                  "A number is a time divided by Saxon-HE 13.0's time for the same case; the\n"
                  "table gives the geometric mean of the %d. Below 1 is faster than Saxon-HE\n"
                  "13.0.\n\n%s\n\nThis port by stage, over the same %d:\n\n%s\n\n"
                  "Measured %s (process record cl %s; the harness cl plan-0644's), the\n"
                  "numbers written from that run's table, [`xt-speedo-run.tsv`](xt-speedo-run.tsv),\n"
                  "by `tools/readme-numbers.py`." % (len(rows), prov["host"], len(agreed), len(agreed),
                                                     "\n".join(table), len(agreed), "\n".join(stages),
                                                     prov["date"], prov["record"]))
    notin = ("- **%d of the %d cases are not in the table**, because at least one of the\n"
             "  four engines failed them or answered them wrongly. This port fails %d and\n"
             "  gets %d wrong; %d use the XSLT 3.0 drafts' map syntax, which every engine\n"
             "  here refuses." % (len(rows) - len(agreed), len(rows), fails, wrong, declined))
    return {"performance": readme, "comparison": comparison, "not-in-table": notin}


def main():
    written = parts()
    written.update(performance())
    check = len(sys.argv) > 1 and sys.argv[1] == "check"
    stale = []
    for name, names in PARTS.items():
        path = os.path.join(ROOT, name)
        text = fresh = open(path, encoding="utf-8").read()
        for part in names:
            begin, end = "<!-- %s -->" % part, "<!-- /%s -->" % part
            b, e = fresh.index(begin) + len(begin), fresh.index(end)
            fresh = fresh[:b] + "\n" + written[part] + "\n" + fresh[e:]
        if fresh != text:
            stale.append(name)
            if not check:
                open(path, "w", encoding="utf-8").write(fresh)
    if check:
        if stale:
            sys.exit("readme-numbers: %s's numbers are not the floors' and the recorded run's (python3 -I tools/readme-numbers.py)" % " and ".join(stale))
        print("readme-numbers: README.md's and docs/performance.md's numbers are the floors' and the recorded run's")
        return
    print(written["headline"] + "\n\n" + written["numbers"] + "\n\n" + written["performance"])


if __name__ == "__main__":
    main()
