"""tools/xslt-ratchet.py — the run-time XSLT compiler's RATCHET (cl plan-0601,
David's decision 1014): one XSLT run's per-case verdicts
(crates/xpath-ir/examples/xslt.rs --verdicts: set, case, verdict, detail)
tallied by feature area and held against the floors in docs/xslt-ratchet.tsv.

  python3 -I tools/xslt-ratchet.py ORACLE VERDICTS FLOORS [--cl CL-VERDICTS] [--codes BOOK] [--refusals REFUSALS] [--book]
  python3 -I tools/xslt-ratchet.py --cells

ORACLE names the oracle the verdicts were judged against (`cl', the CL
engine's answers, $XSLT_ENGINE_ANSWERS; `swift', Swift's export,
$XSLT_SWIFT_EXPORT); FLOORS is docs/xslt-ratchet.tsv (oracle, area, metric,
floor). The metrics, per area and in TOTAL:
  same    byte-identical with CL's answer;
  agree   SAME, ERR-SAME or ERR-CODE (both raised);
  exact   SAME or ERR-SAME (both raised the same code: cl plan-0637);
  passes  (with --cl, CL's docs/xslt30-verdicts.tsv: set, case or `*',
          verdict) agreement on a case CL PASSES — a SAME on a case CL fails
          is CL-FAIL, never a pass (decision 620).
A REFUSED row — route A refused the stylesheet as a processor that is not
schema-aware must (XTSE1650, XTSE1660) and the oracle, which is schema-aware,
did not (cl plan-0715) — is in none of them, as a NOTYET is not; the last line
counts them.
A measured value below its floor is RED (exit 1), naming the area.

THE CODES (cl plan-0637, decision 1077: `our gates and checks should
register a change in error code'). An ERR-CODE row — both raised, at
different codes, or route A's child died where the oracle raised — is held
by name to BOOK (docs/xslt-err-codes.tsv: oracle, set, case, route A's code,
the oracle's code): an ERR-CODE row not in the book at its codes is RED, and
so is a booked row of ORACLE that is not an ERR-CODE at its codes any more,
so any change of code is a change of verdict until it is booked.

THE REFUSALS (cl plan-0688, decision 1176). A REFUSED row whose code was
moved away from the oracle's on purpose — route A, a basic processor, raising
the code XSLT 3.0 §27.2 requires of it where the schema-aware oracle raises
its own — is held by name to REFUSALS (docs/xslt-refusals.tsv: oracle, set,
case, route A's code, the oracle's code, the reason): a booked row of ORACLE
that is not a REFUSED row at its codes is RED, and so is a booked row that
names no reason. It is written by hand, a reason a row, never by --book, and
it counts in no metric, as no REFUSED row does.

--book writes FLOORS back with every floor of ORACLE raised to what was
measured — never lowered — and adds a row for an area that had none, and
writes ORACLE's rows of BOOK anew from the run: the deliberate act, in the
commit of the record that says why. --cells runs the script's own cells.
"""
import os
import re
import sys
import tempfile
from collections import defaultdict

AREAS = [
    ("fn:transform", r"^transform$"),
    ("packages", r"^(package-version|use-package)$"),
    ("xsl:evaluate", r"^evaluate$"),
    ("accumulators", r"^accumulator$"),
    ("xsl:iterate", r"^iterate$"),
    ("streaming", r"^(si-|sf-|sx-|su-)|^(streamable|streaming-fallback|source-document|snapshot)$"),
    ("maps/arrays/JSON", r"^(maps|arrays|json-to-xml|xml-to-json)$"),
    ("format-number/date, xsl:number", r"^(format-number|format-date|format-date-en|number|date)$"),
    ("regex", r"^(regex|analyze-string)$"),
    ("serialization", r"^(output|result-document|character-map|disable-output-escaping|xml-version|current-output-uri)$"),
    ("templates and modes", r"^(apply-templates|apply-imports|mode|declared-modes|template|built-in-templates|next-match|call-template|initial-template|match|tunnel)$"),
    ("schema-aware typing", r"^(import-schema|validation|strip-type-annotations)$"),
]
METRICS = ["same", "agree", "exact", "passes"]
# an ERR-CODE row's detail (examples/xslt.rs code_detail)
CODES = re.compile(r"^got (\S+), the oracle's (\S+)")
BOOK_HEADER = """# docs/xslt-err-codes.tsv — the XSLT ratchet's book of error codes (cl
# plan-0637, decision 1077): every case route A and an oracle both raise on
# at DIFFERENT codes (or where route A's child died), by name: oracle, set,
# case, route A's code, the oracle's code ((none) where its answer names
# none). tools/xslt-ratchet.py holds each ERR-CODE row of a run to its row
# here and each row here to the run, so a change of code is a change of
# verdict, RED until booked; written by tools/xslt-ratchet.sh --book.
"""


def area(s):
    for name, rx in AREAS:
        if re.search(rx, s):
            return name
    return "other"


def read_book(path, width=5):
    rows = []
    if path and os.path.exists(path):
        for line in open(path, encoding="utf-8"):
            if line.startswith("#") or not line.strip():
                continue
            f = line.rstrip("\n").split("\t")
            rows.append(tuple(f[:width] + [""] * (width - len(f))))
    return rows


def main(argv):
    if "--cells" in argv:
        return cells()
    opt = lambda k: argv[argv.index(k) + 1] if k in argv else None
    cl_path, book_path, refusals_path = opt("--cl"), opt("--codes"), opt("--refusals")
    args, skip = [], False
    for a in argv:
        if skip:
            skip = False
        elif a in ("--cl", "--codes", "--refusals"):
            skip = True
        elif not a.startswith("--"):
            args.append(a)
    oracle, verdicts, floors_path = args[0], args[1], args[2]
    cl, whole = {}, {}
    if cl_path:
        for line in open(cl_path, encoding="utf-8"):
            f = line.rstrip("\n").split("\t")
            if len(f) >= 3:
                (whole if f[1] == "*" else cl)[f[0] if f[1] == "*" else (f[0], f[1])] = f[2]
    t = defaultdict(lambda: defaultdict(int))
    coded, refused = [], []
    for line in open(verdicts, encoding="utf-8"):
        f = line.rstrip("\n").split("\t")
        s, c, v = f[0], f[1], f[2]
        detail = f[3] if len(f) > 3 else ""
        if v in ("ERR-CODE", "REFUSED"):
            m = CODES.match(detail)
            (coded if v == "ERR-CODE" else refused).append((oracle, s, c) + ((m.group(1), m.group(2)) if m else ("?", detail)))
        for a in (area(s), "TOTAL"):
            t[a]["cases"] += 1
            if v == "SAME":
                t[a]["same"] += 1
            if v == "REFUSED":
                t[a]["refused"] += 1
            if v in ("SAME", "ERR-SAME"):
                t[a]["exact"] += 1
            if v == "ERR-CODE":
                t[a]["err-code"] += 1
            if v in ("SAME", "ERR-SAME", "ERR-CODE"):
                t[a]["agree"] += 1
                if cl_path and cl.get((s, c), whole.get(s, "")).startswith("OK"):
                    t[a]["passes"] += 1
    metrics = METRICS if cl_path else METRICS[:3]
    rows, header = [], []
    for line in open(floors_path, encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            header.append(line)
            continue
        f = line.rstrip("\n").split("\t")
        rows.append([f[0], f[1], f[2], int(f[3])])
    red = []
    seen = set()
    for r in rows:
        if r[0] != oracle:
            continue
        seen.add((r[1], r[2]))
        got = t[r[1]][r[2]]
        mark = "RED" if got < r[3] else ("above" if got > r[3] else "at")
        if got < r[3]:
            red.append(f"{oracle} {r[1]} {r[2]}: {got} below its floor {r[3]}")
        print(f"{oracle}\t{r[1]}\t{r[2]}\t{got}\tfloor {r[3]}\t{mark}")
    order = [n for n, _ in AREAS] + ["other", "TOTAL"]
    missing = [(a, m) for a in order if a in t for m in metrics if (a, m) not in seen]
    for a, m in missing:
        print(f"{oracle}\t{a}\t{m}\t{t[a][m]}\tno floor")
    # the codes: each ERR-CODE row at its booked codes, each booked row still one
    book = read_book(book_path)
    if book_path and "--book" not in argv:
        booked = {r for r in book if r[0] == oracle}
        for r in coded:
            if r not in booked:
                red.append(f"{oracle} {r[1]}/{r[2]}: ERR-CODE, route A {r[3]}, the oracle {r[4]}: not booked at these codes")
        for r in sorted(booked - set(coded)):
            red.append(f"{oracle} {r[1]}/{r[2]}: booked ERR-CODE at route A {r[3]}, the oracle {r[4]}: not so now")
    # the refusals booked by hand: each still REFUSED at its codes, each with its reason
    for r in sorted(r for r in read_book(refusals_path, 6) if r[0] == oracle):
        if r[:5] not in set(refused):
            red.append(f"{oracle} {r[1]}/{r[2]}: booked REFUSED at route A {r[3]}, the oracle {r[4]}: not so now")
        if not r[5].strip():
            red.append(f"{oracle} {r[1]}/{r[2]}: a booked refusal that names no reason")
    if "--book" in argv:
        for r in rows:
            if r[0] == oracle:
                r[3] = max(r[3], t[r[1]][r[2]])
        rows += [[oracle, a, m, t[a][m]] for a, m in missing]
        rank = {a: i for i, a in enumerate(order)}
        rows.sort(key=lambda r: (r[0], rank.get(r[1], len(rank)), METRICS.index(r[2])))
        with open(floors_path, "w", encoding="utf-8") as out:
            out.writelines(header)
            for r in rows:
                out.write("\t".join(map(str, r)) + "\n")
        print(f"BOOKED {oracle}: {floors_path}")
        if book_path:
            kept = [r for r in book if r[0] != oracle] + sorted(coded)
            kept.sort(key=lambda r: (r[0], r[1], r[2]))
            with open(book_path, "w", encoding="utf-8") as out:
                out.write(BOOK_HEADER)
                for r in kept:
                    out.write("\t".join(r) + "\n")
            print(f"BOOKED {oracle}: {book_path}, {len(coded)} ERR-CODE rows")
    for r in red:
        print("RED " + r)
    print(f"{oracle}: {t['TOTAL']['cases']} cases, SAME {t['TOTAL']['same']}, agree {t['TOTAL']['agree']}, exact {t['TOTAL']['exact']}, ERR-CODE {t['TOTAL']['err-code']}, REFUSED {t['TOTAL']['refused']}"
          + (f", CL passes agreed {t['TOTAL']['passes']}" if cl_path else "") + (" — RED" if red else " — at or above every floor, every code booked"))
    return 1 if red else 0


def cells():
    """The script's own cells: a run at its book GREEN; a code changed, a
    new ERR-CODE row, a booked row turned ERR-SAME each RED by name;
    --book then GREEN again, never lowering a floor; a booked refusal held
    at its codes, RED when its code or verdict moves or it names no reason,
    and never written by --book (cl plan-0688)."""
    d = tempfile.mkdtemp()
    p = lambda n: os.path.join(d, n)

    def write(name, text):
        with open(p(name), "w", encoding="utf-8") as f:
            f.write(text)

    def run(verdicts, book=False):
        write("v.tsv", verdicts)
        from io import StringIO
        out, keep = StringIO(), sys.stdout
        sys.stdout = out
        try:
            rc = main(["cl", p("v.tsv"), p("floors.tsv"), "--codes", p("codes.tsv"), "--refusals", p("refusals.tsv")] + (["--book"] if book else []))
        finally:
            sys.stdout = keep
        return rc, out.getvalue()

    base = "s\ta\tSAME\t\ns\tb\tERR-SAME\tXTSE0010\ns\tc\tERR-CODE\tgot XPST0017, the oracle's XTSE3000\n"
    fixed = base.replace("ERR-CODE\tgot XPST0017, the oracle's XTSE3000", "ERR-SAME\tXTSE3000")
    write("floors.tsv", "# floors\n")
    write("codes.tsv", "")
    write("refusals.tsv", "")
    results = []
    run(base, book=True)
    rc, out = run(base)
    results.append(("at the book", rc == 0))
    rc, out = run(base.replace("got XPST0017", "got XPST0008"))
    results.append(("a code changed", rc == 1 and "s/c: ERR-CODE, route A XPST0008" in out and "s/c: booked ERR-CODE at route A XPST0017" in out))
    rc, out = run(base.replace("ERR-SAME\tXTSE0010", "ERR-CODE\tgot XTSE0020, the oracle's XTSE0010"))
    results.append(("a new ERR-CODE", rc == 1 and "s/b: ERR-CODE, route A XTSE0020" in out and "exact: 1 below its floor 2" in out))
    rc, out = run(fixed)
    results.append(("a booked row now ERR-SAME", rc == 1 and "s/c: booked ERR-CODE" in out))
    rc, out = run(base.replace("SAME\t\n", "REFUSED\tXTSE1650\n", 1))
    results.append(("a refusal is no agreement", rc == 1 and "same: 0 below its floor 1" in out and "agree: 2 below its floor 3" in out and "REFUSED 1" in out))
    run(fixed, book=True)
    rc, out = run(fixed)
    results.append(("re-booked", rc == 0 and "exact\t3\tfloor 3\tat" in out))
    rc, out = run(base)
    results.append(("the floor not lowered by the book", rc == 1 and "exact: 2 below its floor 3" in out))
    # the refusals (cl plan-0688): held by name at their codes, with a reason
    refused = fixed + "s\td\tREFUSED\tgot XTSE1650, the oracle's XTTE1510\n"
    booked = "# refusals\ncl\ts\td\tXTSE1650\tXTTE1510\ta basic processor's code\n"
    write("refusals.tsv", booked)
    rc, out = run(refused)
    results.append(("a booked refusal held", rc == 0 and "REFUSED 1" in out))
    rc, out = run(refused + "s\te\tREFUSED\tgot XTSE1660, the oracle's (none)\n")
    results.append(("a refusal not booked is not held", rc == 0 and "REFUSED 2" in out))
    rc, out = run(refused.replace("got XTSE1650", "got XTSE1660"))
    results.append(("a booked refusal's code changed", rc == 1 and "s/d: booked REFUSED at route A XTSE1650, the oracle XTTE1510: not so now" in out))
    rc, out = run(refused.replace("REFUSED\tgot", "ERR-CODE\tgot"))
    results.append(("a booked refusal turned ERR-CODE", rc == 1 and "s/d: booked REFUSED" in out and "s/d: ERR-CODE, route A XTSE1650" in out))
    write("refusals.tsv", booked.replace("\ta basic processor's code", "\t "))
    rc, out = run(refused)
    results.append(("a booked refusal with no reason", rc == 1 and "s/d: a booked refusal that names no reason" in out))
    run(refused, book=True)
    results.append(("--book leaves the refusals as written", open(p("refusals.tsv"), encoding="utf-8").read() == booked.replace("\ta basic processor's code", "\t ")))
    for name, ok in results:
        print(f"  {'ok ' if ok else 'RED'} {name}")
    ok = all(ok for _, ok in results)
    print("xslt-ratchet cells: " + ("GREEN" if ok else "RED"))
    return 0 if ok else 1


sys.exit(main(sys.argv[1:]))
