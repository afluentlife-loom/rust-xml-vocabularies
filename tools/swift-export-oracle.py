"""tools/swift-export-oracle.py EXPORT OUT — cl plan-0592 S1, widened by cl plan-0601 R2 (tools/xslt-ratchet.sh runs it): Swift's export
(tools/emit-xslt30-corpus.lisp's xslt30-cases.json, the file Swift's
W3CSuiteTests reads) written as the ORACLE-DIR the port's XSLT run reads
(crates/xpath-ir/examples/xslt.rs): OUT/manifest.tsv (case, set, module,
stylesheet, source, ok|error, inline|file, initial template) and
OUT/expected/MODULE.txt (CL's answer and the newline the run adds; for a case
CL raised on, its error text `CODE — message', whose code the run compares,
cl plan-0637). Paths stay absolute (the run takes an absolute path as
written). An inline source is written to OUT/inline/ with its text.

Since plan-0601 a row is the run's ten columns: the case's run-time
parameters (`p' entries, `s' a static one, name and select; the export
carries no `as' and no template parameters) and its initial mode by name, and OUT/options.tsv says
`evaluate yes' (the export was written by CL's xslt30 driver, which enables
xsl:evaluate). A case the run still cannot express — an initial function, an
embedded principal module — is NOT in the manifest: it is
listed in OUT/unexpressed.txt with its reason, one line a case, and counted
apart (never a pass, never a failure of the compiler).
Run as: python3 -I tools/swift-export-oracle.py EXPORT OUT
"""
import json
import os
import sys

export, out = sys.argv[1], sys.argv[2]
d = json.load(open(export, encoding="utf-8"))
os.makedirs(out + "/expected", exist_ok=True)
os.makedirs(out + "/inline", exist_ok=True)
rows, unexpressed, inline_files = [], [], {}
for c in d["cases"]:
    why = [k for k in ("initialFunction", "embeddedStylesheetId") if c.get(k)]
    entries = [f"{'s' if q.get('static') else 'p'}\x1f{q['name']}\x1f{q['select']}" for q in c.get("params") or []]
    if any(ch in e for e in entries for ch in "\t\n\r"):
        why.append("paramText")
    if why:
        unexpressed.append(f"{c['set']}\t{c['name']}\t{'+'.join(why)}")
        continue
    module = f"{c['set']}__{c['name']}".replace("/", "_")
    src = c.get("source")
    if src is None:
        source, origin = "-", "file"
    elif src.startswith("inline:"):
        if src not in inline_files:
            inline_files[src] = f"inline/{len(inline_files):05d}.xml"
            with open(f"{out}/{inline_files[src]}", "w", encoding="utf-8") as f:
                f.write(d["sources"][src])
        source, origin = inline_files[src], "inline"
    else:
        source, origin = src, "file"
    status = "error" if "error" in c else "ok"
    with open(f"{out}/expected/{module}.txt", "w", encoding="utf-8") as f:
        f.write(c["error"] if status == "error" else c["expected"] + "\n")
    rows.append("\t".join([c["name"], c["set"], module, c["stylesheet"], source, status, origin,
                           c.get("initialTemplate") or "-", "\x1e".join(entries) or "-", c.get("initialMode") or "-"]))
with open(out + "/manifest.tsv", "w", encoding="utf-8") as f:
    f.write("\n".join(rows) + "\n")
with open(out + "/options.tsv", "w", encoding="utf-8") as f:
    f.write("evaluate\tyes\n")
with open(out + "/unexpressed.txt", "w", encoding="utf-8") as f:
    f.write("\n".join(unexpressed) + "\n")
print(f"engine {d.get('engine')} cap {d['maxCasesPerSet']}: {len(d['cases'])} cases; "
      f"{len(rows)} in the manifest ({sum(r.split(chr(9))[5] == 'error' for r in rows)} CL errors), "
      f"{len(unexpressed)} unexpressed, {len(inline_files)} inline sources")
