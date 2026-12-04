"""tools/xslt-notices.py — the XSLT ratchet's metric of UNANNOUNCED WRONG ANSWERS
(cl plan-0727, decision 1247): the results of the W3C XSLT 3.0 suite this
processor is known to get wrong, with no error and no conformance notice. A
CEILING, which only falls, beside tools/xslt-ratchet.py's floors.

  python3 -I tools/xslt-notices.py VERDICTS NOTICES BOOK [--book]
  python3 -I tools/xslt-notices.py --cells

VERDICTS and NOTICES are what crates/xpath-ir/examples/xslt.rs writes over the
CL engine's answers (--verdicts: set, case, verdict, detail; --notices: set,
case, verdict, causes). BOOK is docs/xslt-wrong-answers.tsv: the ceiling, and a
row for each result that differs from the engine's, judged by the suite's own
assertions (cl plan-0727's judge), KIND SET CASE WHY:
  wrong    the specification wants another result, or an error; WHY its cause
  both     the same, where the engine gives the same wrong result
  right    the assertions accept it: a difference the specification allows
  choice   the specification leaves the answer to the processor
  driver   the ratchet's driver asks it wrongly
  other    the case is another version's
  noticed  a right result that comes with a notice: WHY it does
RED: a differing result that is not judged here (so a new one is), a right
result that comes with a notice and is not `noticed', or more unannounced wrong
answers than the ceiling. --book lowers the ceiling to what was measured, and
raises it never; the rows are written by hand, as the judgements they are.
"""
import os
import sys
import tempfile


def rows(path, n):
    with open(path, encoding="utf-8", newline="\n") as f:
        return [(x + [""] * n)[:n] for x in (l.rstrip("\n").split("\t") for l in f if l.strip() and not l.startswith("#"))]


def main(argv):
    if "--cells" in argv:
        return cells()
    verdicts, notices, book = [a for a in argv if not a.startswith("--")][:3]
    ceiling, judged, noticed = None, {}, {}
    for kind, s, c, why in rows(book, 4):
        if kind == "ceiling":
            ceiling = int(s)
        elif kind == "noticed":
            noticed[s, c] = why
        else:
            judged[s, c] = (kind, why)
    said = {(s, c): causes.split() for s, c, _, causes in rows(notices, 4)}
    red, wrong, silent = [], 0, []
    for s, c, v, detail in rows(verdicts, 4):
        differs = v == "DIFF" or v == "ERR-DIFF" and detail.startswith("the engine raised")
        kind, _ = judged.get((s, c), (None, ""))
        if differs and kind is None:
            red.append(f"{s}/{c}: a result that differs from the engine's and is judged nowhere")
        if kind == "wrong" and differs or kind == "both" and v == "SAME":
            wrong += 1
            if (s, c) not in said:
                silent.append((s, c))
        elif (s, c) in said and not (kind in ("choice", "driver", "other") and differs) and (s, c) not in noticed:
            red.append(f"{s}/{c}: a right result with a notice, {' '.join(said[s, c])}")
    for k, why in noticed.items():
        if not why.strip():
            red.append(f"{k[0]}/{k[1]}: a notice on a right result, with no reason")
        if k not in said:
            red.append(f"{k[0]}/{k[1]}: booked as noticed, and has no notice")
    n = len(silent)
    if "--book" in argv and (ceiling is None or n < ceiling):
        with open(book, encoding="utf-8") as f:
            lines = [l for l in f if not l.startswith("ceiling\t")]
        at = next((i for i, l in enumerate(lines) if l.strip() and not l.startswith("#")), len(lines))
        with open(book, "w", encoding="utf-8") as f:
            f.writelines(lines[:at] + [f"ceiling\t{n}\n"] + lines[at:])
        ceiling = n
    if ceiling is None:
        red.append("the book has no ceiling")
    elif n > ceiling:
        red.append(f"{n} unannounced wrong answers, above the ceiling {ceiling}: " + " ".join(f"{s}/{c}" for s, c in silent[:20]))
    for r in red:
        print("RED " + r)
    print(f"notices: {wrong} known wrong answers, {wrong - n} announced, {n} unannounced (ceiling {ceiling}); {len(noticed)} right results with a notice, each booked" + (" — RED" if red else ""))
    return 1 if red else 0


def cells():
    """The script's own cells, each a planted run."""
    d = tempfile.mkdtemp()
    from io import StringIO

    def run(verdicts, notices, book, *flags):
        for name, text in (("v", verdicts), ("n", notices), ("b", book)):
            with open(os.path.join(d, name), "w", encoding="utf-8") as f:
                f.write(text)
        out, keep = StringIO(), sys.stdout
        sys.stdout = out
        try:
            rc = main([os.path.join(d, x) for x in "vnb"] + list(flags))
        finally:
            sys.stdout = keep
        with open(os.path.join(d, "b"), encoding="utf-8") as f:
            return rc, out.getvalue(), f.read()

    v = "s\ta\tSAME\t\ns\tb\tDIFF\tgot\ns\tc\tERR-DIFF\tthe engine raised; got\ns\td\tDIFF\tgot\ns\te\tSAME\t\n"
    b = "# the book\nceiling\t1\nwrong\ts\tb\tx\nwrong\ts\tc\ty\nright\ts\td\t\n"
    results = []

    def cell(name, got, *want):
        results.append((name, all(w if isinstance(w, bool) else w in got[1] for w in want)))

    r = run(v, "s\tb\tDIFF\tx\n", b)
    cell("at the ceiling", r, r[0] == 0, "2 known wrong answers, 1 announced, 1 unannounced")
    r = run(v, "", b)
    cell("a notice lost", r, r[0] == 1, "2 unannounced wrong answers, above the ceiling 1")
    r = run(v, "s\tb\tDIFF\tx\ns\ta\tSAME\tx\n", b)
    cell("a right result with a notice", r, r[0] == 1, "s/a: a right result with a notice, x")
    r = run(v, "s\tb\tDIFF\tx\ns\ta\tSAME\tx\n", b + "noticed\ts\ta\tunseen here\n")
    cell("… booked with its reason", r, r[0] == 0)
    r = run(v, "s\tb\tDIFF\tx\ns\ta\tSAME\tx\n", b + "noticed\ts\ta\t\n")
    cell("… booked with none", r, r[0] == 1, "with no reason")
    r = run(v, "s\tb\tDIFF\tx\n", b + "noticed\ts\ta\tunseen\n")
    cell("a booked notice gone", r, r[0] == 1, "has no notice")
    r = run(v.replace("s\te\tSAME", "s\te\tDIFF"), "s\tb\tDIFF\tx\n", b)
    cell("a new difference is judged nowhere", r, r[0] == 1, "s/e: a result that differs")
    r = run(v.replace("s\tb\tDIFF\tgot", "s\tb\tSAME\t"), "", b)
    cell("a wrong answer put right is none", r, r[0] == 0, "1 known wrong answers")
    r = run(v, "s\tb\tDIFF\tx\n", b + "both\ts\te\tz\n")
    cell("both engines wrong counts", r, r[0] == 1, "3 known wrong answers, 1 announced, 2 unannounced")
    r = run(v, "s\tb\tDIFF\tx\ns\tc\tERR-DIFF\ty\n", b, "--book")
    cell("the ceiling falls", r, r[0] == 0, "ceiling\t0\n" in r[2])
    r = run(v, "", b, "--book")
    cell("… and never rises", r, r[0] == 1, "ceiling\t1\n" in r[2])
    for name, ok in results:
        print(f"  {'ok ' if ok else 'RED'} {name}")
    ok = all(o for _, o in results)
    print("xslt-notices cells: " + ("GREEN" if ok else "RED"))
    return 0 if ok else 1


sys.exit(main(sys.argv[1:]))
