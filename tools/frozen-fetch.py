"""tools/frozen-fetch.py — an EXTERNAL input of docs/frozen-inputs.tsv fetched
from the CL project's table store, and checked to be the bytes pinned
(cl plan-0718, decision 1230). Until then an external row named its input by
digest alone, and the inputs were scratch: when they were deleted the ratchet
that reads them could not be run against what it was booked over.

  python3 -I tools/frozen-fetch.py VAR...      # fetch, check, print `export VAR=PATH' each
  python3 -I tools/frozen-fetch.py --check     # every external row archived as its pin, or saying why it is not
  python3 -I tools/frozen-fetch.py --cells     # this tool's own cells, over planted stores
  python3 -I tools/frozen-fetch.py --pack DIR OUT   # DIR as the deterministic archive the store keeps

THE FETCH COLUMN, the eighth (crates/xpath-ir/tests/frozen_inputs.rs reads the
first seven): `table-store RECORD/NAME SHA256 file|tar', the store's entry
RECORD/NAME.SHA256.tsv (cl tools/table-store.sh's layout, its `get'), whose
SHA-256 is SHA256; `file' is the input itself, `tar' a directory input packed
by --pack (members sorted, times, owners and modes fixed), unpacked under
$FROZEN_FETCH_DIR (default target/frozen-inputs/) before it is checked. The
store is $TABLE_STORE, else $PLAY_ROOT/.state/tables when $PLAY_ROOT is set,
as cl tools/table-store.sh finds it (the project's archive of pinned inputs);
neither set, the fetch says so and stops.
An input that is not archived says why, `none: REASON' (cl plan-0720,
decision 1236): --check FAILS an external row whose fetch column is missing,
empty, `-' or `none:' with no reason, so a pinned input is archived or
explained, and a fetch path removed is seen; a `none' row's fetch is refused
with its reason.

A fetched input is handed back only when its digest, by the header's rule (a
file's SHA-256; a directory's the SHA-256 of `find . -type f -print0 | LC_ALL=C
sort -z | xargs -0 sha256sum', its bytes the files' total), and its bytes are
the row's pinned ones; otherwise it is REFUSED, naming the row, both digests
and why. Nothing here writes a pin.
"""
import hashlib
import io
import os
import shutil
import sys
import tarfile
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


class Refused(Exception):
    pass


def store_dir():
    store = os.environ.get("TABLE_STORE")
    if not store and os.environ.get("PLAY_ROOT"):
        store = os.path.join(os.environ["PLAY_ROOT"], ".state", "tables")
    if not store:
        sys.exit("frozen-fetch: set $TABLE_STORE to the table store's directory "
                 "(the project's archive of pinned inputs), or $PLAY_ROOT")
    return store


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def digest(path):
    """(SHA-256, bytes) of PATH by frozen-inputs.tsv's rule."""
    if not os.path.isdir(path):
        return sha256_file(path), os.path.getsize(path)
    names, total = [], 0
    for d, dirs, files in os.walk(path):
        for f in files:
            full = os.path.join(d, f)
            if os.path.islink(full) or not os.path.isfile(full):
                raise Refused(f"{full} is not a regular file")
            rel = "./" + os.path.relpath(full, path)
            if "\\" in rel or "\n" in rel:
                raise Refused(f"{rel}: a name sha256sum would escape")
            names.append(rel)
            total += os.path.getsize(full)
    manifest = "".join(f"{sha256_file(os.path.join(path, n[2:]))}  {n}\n"
                       for n in sorted(names, key=lambda n: n.encode()))
    return hashlib.sha256(manifest.encode()).hexdigest(), total


NONE = "none:"


def rows(tsv_path):
    """{VAR: (sha256, bytes, fetch)} for the external rows: fetch a table-store
    path or `none: REASON' as written, None when missing, empty or `-'."""
    out = {}
    with open(tsv_path, encoding="utf-8") as f:
        for line in f:
            if line.startswith("#") or not line.strip():
                continue
            cols = line.rstrip("\n").split("\t")
            if len(cols) >= 4 and cols[3] == "external":
                out[cols[0].lstrip("$")] = (cols[1], cols[2], cols[7] if len(cols) > 7 and cols[7] not in ("", "-") else None)
    return out


def pack(src, out):
    """SRC, a directory, as a tar whose bytes depend on SRC's files alone."""
    names = []
    for d, dirs, files in os.walk(src):
        for f in files:
            names.append(os.path.relpath(os.path.join(d, f), src))
    with open(out, "wb") as raw, tarfile.open(fileobj=raw, mode="w", format=tarfile.PAX_FORMAT) as t:
        for n in sorted(names, key=lambda n: n.encode()):
            info = tarfile.TarInfo(n)
            info.size = os.path.getsize(os.path.join(src, n))
            info.mtime, info.mode, info.uid, info.gid, info.uname, info.gname = 0, 0o644, 0, 0, "", ""
            with open(os.path.join(src, n), "rb") as f:
                t.addfile(info, f)


def unpack(archive, dest):
    with tarfile.open(archive, mode="r:") as t:
        for m in t.getmembers():
            p = os.path.normpath(m.name)
            if not m.isfile() or p.startswith("..") or os.path.isabs(p):
                raise Refused(f"{archive}: member {m.name!r} is not a plain file inside the directory")
        for m in t.getmembers():
            target = os.path.join(dest, os.path.normpath(m.name))
            os.makedirs(os.path.dirname(target), exist_ok=True)
            with t.extractfile(m) as src, open(target, "wb") as f:
                shutil.copyfileobj(src, f)


def unarchived(spec):
    """The reason a fetch column declares its input not archived; "" for a
    `none:' that gives none; None for a fetch path."""
    return spec[len(NONE):].strip() if spec.startswith(NONE) else None


def fetch(var, row, into):
    """The checked path of VAR's input, fetched from the store; Refused otherwise."""
    pin, pin_bytes, spec = row
    if spec is None:
        raise Refused(f"${var}: no fetch path in docs/frozen-inputs.tsv, and no reason it is not archived")
    if unarchived(spec) is not None:
        raise Refused(f"${var}: not archived: {unarchived(spec) or '(no reason given)'}")
    parts = spec.split()
    if len(parts) != 4 or parts[0] != "table-store" or parts[3] not in ("file", "tar"):
        raise Refused(f"${var}: fetch path {spec!r} is not `table-store RECORD/NAME SHA256 file|tar'")
    key, sha, form = parts[1], parts[2], parts[3]
    entry = os.path.join(store_dir(), f"{key}.{sha}.tsv")
    if not os.path.isfile(entry):
        raise Refused(f"${var}: {entry} is not in the table store (fetch it from the mirror)")
    got = sha256_file(entry)
    if got != sha:
        raise Refused(f"${var}: {entry} hashes {got}, not the {sha} it is stored under")
    if form == "file":
        path = entry
    else:
        path = os.path.join(into, var)
        shutil.rmtree(path, ignore_errors=True)
        os.makedirs(path)
        unpack(entry, path)
    now, n = digest(path)
    if now != pin or str(n) != pin_bytes:
        raise Refused(f"${var}: the fetched input is sha256 {now} ({n} bytes); docs/frozen-inputs.tsv pins {pin} ({pin_bytes} bytes)")
    return path


def check(table, into):
    """--check over TABLE: (lines, failures). An external row passes when its
    archived input is its pin, or when it declares `none: REASON'."""
    lines, bad = [], 0
    for var, row in table.items():
        why = None if row[2] is None else unarchived(row[2])
        if row[2] is None or why == "":
            bad += 1
            lines.append(f"  FAIL  ${var}: no fetch path and no reason it is not archived (`none: REASON')")
            continue
        if why is not None:
            lines.append(f"  none  ${var}: {why}")
            continue
        try:
            p = fetch(var, row, into)
            lines.append(f"  pass  ${var}: {p} is the pinned {row[0]} ({row[1]} bytes)")
        except Refused as e:
            bad += 1
            lines.append(f"  FAIL  {e}")
    return lines, bad


def cells():
    """Planted stores: each refusal by its reason, and the good inputs handed back."""
    failures, n = [], 0
    with tempfile.TemporaryDirectory() as tmp:
        store = os.path.join(tmp, "store")
        os.environ["TABLE_STORE"] = store
        os.makedirs(os.path.join(store, "rec"))
        d = os.path.join(tmp, "dir")
        os.makedirs(os.path.join(d, "expected"))
        for name, text in (("manifest.tsv", "a\tb\n"), ("expected/x.txt", "<x/>\n"), ("expected/y.txt", "XTDE0040 — no\n")):
            with open(os.path.join(d, name), "w", encoding="utf-8") as f:
                f.write(text)
        tar_a, tar_b = os.path.join(tmp, "a.tar"), os.path.join(tmp, "b.tar")
        pack(d, tar_a)
        os.utime(os.path.join(d, "manifest.tsv"), (1, 1))
        pack(d, tar_b)
        dsha, dbytes = digest(d)
        tsha = sha256_file(tar_a)
        shutil.copy(tar_a, os.path.join(store, "rec", f"dir.{tsha}.tsv"))
        fpath = os.path.join(tmp, "export.json")
        with open(fpath, "w", encoding="utf-8") as f:
            f.write('{"cases":[]}\n')
        fsha, fbytes = digest(fpath)
        shutil.copy(fpath, os.path.join(store, "rec", f"export.{fsha}.tsv"))
        into = os.path.join(tmp, "into")

        def case(label, var, row, refusal):
            nonlocal n
            n += 1
            try:
                p = fetch(var, row, into)
                ok = refusal is None and digest(p) == (row[0], int(row[1]))
                why = f"handed back {p}"
            except Refused as e:
                ok = refusal is not None and refusal in str(e)
                why = str(e)
            if not ok:
                failures.append(f"{label}: {why}")
            print(f"  {'pass' if ok else 'FAIL'}  {label}")

        good_dir = (dsha, str(dbytes), f"table-store rec/dir {tsha} tar")
        good_file = (fsha, str(fbytes), f"table-store rec/export {fsha} file")
        n += 1
        if sha256_file(tar_a) != sha256_file(tar_b):
            failures.append("pack: two packings of one directory differ by a file's time")
        print(f"  {'pass' if sha256_file(tar_a) == sha256_file(tar_b) else 'FAIL'}  pack is a function of the files alone")
        case("a directory archived, unpacked to its pin", "D", good_dir, None)
        case("a file archived, its own pin", "F", good_file, None)
        case("no fetch path", "D", (dsha, str(dbytes), None), "no fetch path")
        case("a malformed fetch path", "D", (dsha, str(dbytes), "table-store rec/dir"), "is not `table-store")
        case("not in the store", "D", (dsha, str(dbytes), f"table-store rec/gone {tsha} tar"), "is not in the table store")
        case("another pin", "D", ("0" * 64, str(dbytes), good_dir[2]), "docs/frozen-inputs.tsv pins")
        case("another byte count", "F", (fsha, str(fbytes + 1), good_file[2]), "docs/frozen-inputs.tsv pins")
        bad = os.path.join(store, "rec", f"export.{fsha}.tsv")
        with open(bad, "ab") as f:
            f.write(b" ")
        case("a stored byte changed", "F", good_file, "not the")
        evil = os.path.join(tmp, "evil.tar")
        with tarfile.open(evil, "w") as t:
            info = tarfile.TarInfo("../escape.txt")
            info.size = 1
            t.addfile(info, io.BytesIO(b"x"))
        esha = sha256_file(evil)
        shutil.copy(evil, os.path.join(store, "rec", f"evil.{esha}.tsv"))
        case("a member outside the directory", "D", (dsha, str(dbytes), f"table-store rec/evil {esha} tar"), "is not a plain file inside")
        case("a `none' row's fetch refused with its reason", "D", (dsha, str(dbytes), "none: kept nowhere"), "not archived: kept nowhere")

        def planted(label, fetch_column, verdict):
            """--check over a planted table: one good archived row and one row
            whose fetch column is FETCH_COLUMN (None: no eighth column)."""
            nonlocal n
            n += 1
            tsv = os.path.join(tmp, "planted.tsv")
            with open(tsv, "w", encoding="utf-8") as f:
                f.write(f"$F\t{fsha}\t{fbytes}\texternal\t-\t-\tplanted\t{good_file[2]}\n")
                f.write(f"$P\t{dsha}\t{dbytes}\texternal\t-\t-\tplanted" + ("" if fetch_column is None else f"\t{fetch_column}") + "\n")
            shutil.copy(fpath, os.path.join(store, "rec", f"export.{fsha}.tsv"))
            lines, bad = check(rows(tsv), into)
            p = next(l for l in lines if "$P" in l)
            ok = (bad == 0 and p.startswith("  none")) if verdict == "pass" else (bad == 1 and p.startswith("  FAIL") and verdict in p)
            if not ok:
                failures.append(f"{label}: {lines} ({bad} failing)")
            print(f"  {'pass' if ok else 'FAIL'}  {label}")

        planted("--check: no eighth column", None, "no reason it is not archived")
        planted("--check: a fetch column empty", "", "no reason it is not archived")
        planted("--check: a fetch column `-'", "-", "no reason it is not archived")
        planted("--check: `none:' with no reason", "none:  ", "no reason it is not archived")
        planted("--check: `none: REASON' passes, naming it", "none: kept nowhere on purpose", "pass")
    print(f"frozen-fetch cells: {n - len(failures)} of {n} pass")
    for f in failures:
        print(f"FAIL {f}")
    return not failures


def main(argv):
    tsv = os.path.join(ROOT, "docs", "frozen-inputs.tsv")
    into = os.environ.get("FROZEN_FETCH_DIR") or os.path.join(ROOT, "target", "frozen-inputs")
    if argv[:1] == ["--cells"]:
        return 0 if cells() else 1
    if argv[:1] == ["--pack"] and len(argv) == 3:
        pack(argv[1], argv[2])
        print(f"{sha256_file(argv[2])} {argv[2]}")
        return 0
    table = rows(tsv)
    if argv[:1] == ["--check"]:
        lines, bad = check(table, into)
        print("\n".join(lines))
        print("GREEN" if not bad else "RED")
        return 1 if bad else 0
    if not argv or any(a.startswith("-") for a in argv):
        print(__doc__.split("\n\n")[1], file=sys.stderr)
        return 2
    status = 0
    for var in argv:
        var = var.lstrip("$")
        if var not in table:
            print(f"frozen-fetch: ${var} is no external row of docs/frozen-inputs.tsv", file=sys.stderr)
            status = 1
            continue
        try:
            print(f"export {var}={fetch(var, table[var], into)}")
        except Refused as e:
            print(f"frozen-fetch: REFUSED {e}", file=sys.stderr)
            status = 1
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
