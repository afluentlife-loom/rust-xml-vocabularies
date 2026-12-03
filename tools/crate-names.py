#!/usr/bin/env python3
"""tools/crate-names.py — the crate-name prefix, applied and checked
(cl plan-0655; David's decisions 1106 and 1108).

    python3 -I tools/crate-names.py check     # every name agrees with the setting
    python3 -I tools/crate-names.py apply     # rewrite the names to the setting

THE SETTING is one value, `prefix' in the workspace Cargo.toml's
[workspace.metadata.crate-names] table. Every crate of the port is the
package PREFIX-BASE (BASES below: weft-xdm, weft-xpath-ir, ...; no prefix:
BASE), and every dependency inside the workspace is declared once, in
[workspace.dependencies], under its unprefixed key with `package =
"PREFIX-BASE"'. So the Rust that names a DEPENDENCY (`use xdm::...') reads
the same under any prefix — the generated stylesheet modules among it,
frozen inputs (docs/frozen-inputs.tsv) — and a rename touches only:

  * each crate's [package] name (and the command's [[bin]] name, the
    prefix itself: `weft');
  * the `package = ' of each [workspace.dependencies] entry;
  * a crate's paths to ITSELF in its own tests, examples, benches and doc
    comments (`weft_xdm::tree::NodeRef' inside crates/xdm), which no key
    can alias — except xpath-ffi's, whose library keeps the name its hosts
    link (`[lib] name = "xpath_ffi"': libxpath_ffi, uniffi.xpath_ffi);
  * a `cargo ... -p NAME' / `--package NAME' / `--exclude NAME' /
    `cargo install NAME' in the scripts and documents;
  * the generated crates' dependency lines on the kernel (crates/stylesheets/
    */Cargo.toml: `xdm = { package = "PREFIX-xdm", path = ... }'), the very
    lines the CL emitters write from the same setting (cl
    tools/rust-stylesheet-ratchet.lisp WRITE-MANIFESTS, tools/compile-
    stylesheet-rust.lisp KERNEL-DEPENDENCY), so a rename needs no Lisp image
    and a regeneration there writes what APPLY wrote.

APPLY reads the prefix the manifests carry now (crates/xdm's package name)
and rewrites each of those from it to the setting; CHECK fails, naming each
place, when any of them disagrees with the setting. Neither touches a frozen
input (docs/frozen-inputs.tsv), docs/investigations/ (records of what was)
or the generated stylesheet crates' sources (their modules are frozen inputs
and name the kernel by its key). Python's standard library only; nothing is
fetched or published.
"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# (base, crate directory): every crate a user of the port may depend on.
BASES = [
    ("xdm-generated", "crates/xdm-generated"),
    ("xdm", "crates/xdm"),
    ("xquery-parser", "crates/xquery-parser"),
    ("xpath-ir", "crates/xpath-ir"),
    ("xpath-parse", "crates/xpath-parse"),
    ("xpath-ffi", "crates/xpath-ffi"),
    ("xslt-runner", "crates/xslt-runner"),
    ("svg-syntax", "crates/svg-syntax"),
    ("xforms", "crates/xforms"),
    ("xml", "crates/xml"),
    # cl plan-0709's crate, listed by cl plan-0724
    ("xpointer", "crates/xpointer"),
]
# a library whose name is a host artefact's, not the package's
PINNED_LIB = {"xpath-ffi": "xpath_ffi"}
# the command's crate: its binary is the prefix itself (decision 1109: `weft')
COMMAND = "xml"
TEXT_EXT = (".rs", ".md", ".sh", ".py", ".mjs", ".toml", ".kt", ".kts", ".swift", ".txt")
# never rewritten: what a record or a frozen row says was done, and Lisp, which
# the CL tree's structure editors edit (its .lisp files here name a package by
# its -p in a string, checked below, not rewritten)
KEPT = ("docs/investigations/", "docs/frozen-inputs.tsv", "crates/stylesheets/",
        # its header line is written into the frozen grammars
        # (crates/xquery-parser/src/grammar*.rs), which tests/grammar.rs holds
        # to a fresh generation: the name it writes is the one they carry
        "crates/xquery-parser/src/gen.rs")


def setting():
    text = open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8").read()
    m = re.search(r"^\[workspace\.metadata\.crate-names\]\s*\n(?:#.*\n|\s*\n)*prefix\s*=\s*\"([a-z0-9-]*)\"", text, re.M)
    if not m:
        sys.exit("crate-names: no prefix in Cargo.toml's [workspace.metadata.crate-names]")
    return m.group(1)


def package(prefix, base):
    return "%s-%s" % (prefix, base) if prefix else base


def ident(name):
    return name.replace("-", "_")


def bin_name(prefix):
    return prefix or COMMAND


def current_prefix():
    text = open(os.path.join(ROOT, "crates/xdm/Cargo.toml"), encoding="utf-8").read()
    name = re.search(r'^name = "([a-z0-9-]+)"', text, re.M).group(1)
    return name[: -len("-xdm")] if name.endswith("-xdm") else ""


def frozen():
    rows = set()
    for line in open(os.path.join(ROOT, "docs/frozen-inputs.tsv"), encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        rows.add(line.split("\t", 1)[0])
    return rows


def tracked():
    out = subprocess.run(["git", "-C", ROOT, "ls-files", "-z"], capture_output=True, check=True).stdout
    return [p for p in out.decode().split("\0") if p]


def editable(path, frozen_rows):
    return (path not in frozen_rows and not path.startswith(KEPT) and path.endswith(TEXT_EXT)
            and os.path.isfile(os.path.join(ROOT, path)))


def cargo_name_re(name):
    """`-p NAME', `--package NAME', `--exclude NAME', `cargo install NAME' (quoted or not), NAME whole."""
    return re.compile(r"((?:-p|--package|--exclude|cargo install)\s+['\"]?)%s(?![\w-])" % re.escape(name))


def self_path_re(lib):
    return re.compile(r"(?<![\w:])%s(?=::|;|\s+as\b)" % re.escape(lib))


def rewrite(old, new, write):
    """The edits from prefix OLD to NEW: (path, count) each; written when WRITE."""
    frozen_rows = frozen()
    edits = {}

    def edit(path, fn):
        full = os.path.join(ROOT, path)
        text = open(full, encoding="utf-8").read()
        new_text, n = fn(text)
        if n:
            edits[path] = edits.get(path, 0) + n
            if write:
                open(full, "w", encoding="utf-8").write(new_text)

    for base, d in BASES:
        manifest = d + "/Cargo.toml"
        edit(manifest, lambda t, b=base: re.subn(r'^name = "%s"$' % re.escape(package(old, b)), 'name = "%s"' % package(new, b), t, count=1, flags=re.M))
        if base == COMMAND:
            edit(manifest, lambda t: re.subn(r'(\[\[bin\]\]\nname = )"%s"' % re.escape(bin_name(old)), r'\1"%s"' % bin_name(new), t))
    # [workspace.dependencies]: `package = "OLD-BASE"' (none when OLD is empty)
    def deps(t):
        n = 0
        for base, _ in BASES:
            if base == COMMAND:
                continue
            pat = re.compile(r'^(%s = \{ )(?:package = "%s", )?(path = )' % (re.escape(base), re.escape(package(old, base))), re.M)
            rep = (r'\1package = "%s", \2' % package(new, base)) if new else r"\1\2"
            t, k = pat.subn(rep, t, count=1)
            n += k if old != new else 0
        return t, n
    edit("Cargo.toml", deps)
    for path in tracked():
        if re.match(r"^crates/stylesheets/[^/]+/Cargo\.toml$", path):
            edit(path, lambda t: generated_deps(t, old, new))
    for path in tracked():
        if not editable(path, frozen_rows):
            continue
        for base, d in BASES:
            # cargo's package arguments, everywhere
            edit(path, lambda t, b=base: cargo_name_re(package(old, b)).subn(r"\g<1>%s" % package(new, b), t))
            # a crate's paths to itself, inside its own directory
            if base not in PINNED_LIB and path.startswith(d + "/") and path.endswith((".rs", ".md")):
                edit(path, lambda t, b=base: self_path_re(ident(package(old, b))).subn(ident(package(new, b)), t))
    return edits


GENERATED_KEYS = ("xdm", "xdm-generated", "xslt-runner")


def generated_dep(key, path, prefix):
    """A generated crate's dependency line, as the CL emitters write it
    (KERNEL-DEPENDENCY)."""
    return ('%s = { package = "%s-%s", path = "%s" }' % (key, prefix, key, path)) if prefix else ('%s = { path = "%s" }' % (key, path))


def generated_deps(text, old, new):
    """TEXT, a generated crate's Cargo.toml, its kernel dependencies moved
    from prefix OLD to NEW: (text, the lines moved)."""
    moved = [0]
    for key in GENERATED_KEYS:
        pat = re.compile(r'^%s = \{ (?:package = "[a-z0-9-]+", )?path = "([^"]+)" \}$' % re.escape(key), re.M)

        def one(m, key=key):
            if old != new and m.group(0) == generated_dep(key, m.group(1), old):
                moved[0] += 1
                return generated_dep(key, m.group(1), new)
            return m.group(0)
        text = pat.sub(one, text)
    return text, moved[0]


def check(prefix):
    problems = []
    for base, d in BASES:
        text = open(os.path.join(ROOT, d, "Cargo.toml"), encoding="utf-8").read()
        name = re.search(r'^name = "([a-z0-9-]+)"', text, re.M).group(1)
        if name != package(prefix, base):
            problems.append("%s/Cargo.toml: package %s, the setting says %s" % (d, name, package(prefix, base)))
        if base in PINNED_LIB and ('name = "%s"' % PINNED_LIB[base]) not in text:
            problems.append("%s/Cargo.toml: [lib] name is not %s" % (d, PINNED_LIB[base]))
        if base == COMMAND and not re.search(r'\[\[bin\]\]\nname = "%s"' % re.escape(bin_name(prefix)), text):
            problems.append("%s/Cargo.toml: [[bin]] name is not %s" % (d, bin_name(prefix)))
    for path in tracked():
        if re.match(r"^crates/stylesheets/[^/]+/Cargo\.toml$", path):
            text = open(os.path.join(ROOT, path), encoding="utf-8").read()
            for key in GENERATED_KEYS:
                for m in re.finditer(r'^%s = \{ (?:package = "[a-z0-9-]+", )?path = "([^"]+)" \}$' % re.escape(key), text, re.M):
                    if m.group(0) != generated_dep(key, m.group(1), prefix):
                        problems.append("%s: `%s', the setting writes `%s'" % (path, m.group(0), generated_dep(key, m.group(1), prefix)))
    ws = open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8").read()
    for base, d in BASES:
        if base == COMMAND:
            continue
        want = ('%s = { package = "%s", path = "%s", version = ' % (base, package(prefix, base), d)) if prefix else ('%s = { path = "%s", version = ' % (base, d))
        if want not in ws:
            problems.append("Cargo.toml: [workspace.dependencies] has no `%s...'" % want)
    # nothing still names the crates under another prefix: a rename from the
    # setting to itself must find nothing to do, and the names the scripts
    # pass to cargo must be packages of this workspace
    others = rewrite("", prefix, False) if prefix else {}
    problems += ["%s: %d unprefixed name(s)" % (p, n) for p, n in sorted(others.items()) if p != "Cargo.toml" and not p.endswith("/Cargo.toml")]
    names = {package(prefix, b) for b, _ in BASES} | {"uniffi-bindgen", "catalog-stylesheet", "xslt30-stylesheets"}
    arg = re.compile(r"(?:-p|--package|--exclude)\s+['\"]?([a-z][a-z0-9_*-]*)")
    frozen_rows = frozen()
    for path in tracked():
        if path in frozen_rows or path.startswith(KEPT) or not os.path.isfile(os.path.join(ROOT, path)):
            continue
        for k, line in enumerate(open(os.path.join(ROOT, path), encoding="utf-8", errors="replace"), 1):
            if "cargo" not in line and "-p " not in line:
                continue
            for m in arg.finditer(line):
                n = m.group(1).rstrip("*")
                if n in names or n.startswith("xslt30-stylesheets") or re.match(r"^[A-Z$]", m.group(1)):
                    continue
                if any(n == b or n.endswith("-" + b) for b, _ in BASES):
                    problems.append("%s:%d: cargo -p %s, the setting says %s" % (path, k, n, package(prefix, next(b for b, _ in BASES if n == b or n.endswith("-" + b)))))
    return problems


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "check"
    prefix = setting()
    if mode == "apply":
        old = current_prefix()
        if old == prefix:
            print("crate-names: already %r; nothing to apply" % prefix)
        else:
            edits = rewrite(old, prefix, True)
            for p, n in sorted(edits.items()):
                print("  %-60s %4d" % (p, n))
            print("crate-names: %r -> %r, %d edits in %d files" % (old, prefix, sum(edits.values()), len(edits)))
        mode = "check"
    if mode == "check":
        problems = check(prefix)
        for p in problems:
            print("  " + p)
        print("crate-names: prefix %r, %s" % (prefix, "every name agrees" if not problems else "%d disagreement(s)" % len(problems)))
        sys.exit(1 if problems else 0)
    sys.exit("usage: tools/crate-names.py [check|apply]")


if __name__ == "__main__":
    main()
