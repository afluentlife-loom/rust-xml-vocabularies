#!/usr/bin/env python3
"""tools/api-diff.py — the published crates' public API at two commits,
compared (cl plan-0724; David's decision 1246: a release says what broke).

    python3 -I tools/api-diff.py OLD NEW [CRATE ...]   # the changes, per crate
    python3 -I tools/api-diff.py --list REV [CRATE ...] # one commit's public API

OLD, NEW and REV are commits (git rev-parse); CRATE a published package
(weft-xdm, ...); none named, every member whose manifest does not say
`publish = false'. Each commit's tree is exported by `git archive' into a
scratch directory (the repository is only read) and documented by rustdoc
as JSON — `cargo rustdoc -p CRATE --lib -- -Z unstable-options
--output-format json', on the stable toolchain through RUSTC_BOOTSTRAP=1
(rustdoc's JSON output is unstable; dev-time only, no crate fetched beyond
what the build already uses) — with the features docs.rs documents at NEW
([package.metadata.docs.rs] features, else none), at both commits where
the crate defines them, so a feature's items are not read as new. Both
commits are read by the same toolchain, so the JSON's format
(format_version) is one.

ONE LINE PER PUBLIC ITEM, as a consumer reaches it from the crate's root
(re-exports followed): its kind and path, and its signature — a function's
parameters and result, a struct's public fields, an enum's variants, a
trait's items, a constant's or a type alias's type, and each inherent
method and trait implementation of a public type (auto and blanket
implementations left out). The diff prints `- LINE' (gone or changed from)
and `+ LINE' (new or changed to) per crate; a changed signature is a `-'
and a `+' of the same path. Exit 0; 1 with --check when anything changed;
2 on a build failure. API_DIFF_TARGET=DIR keeps rustdoc's target
directory between runs (default: a scratch one, deleted).
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def run(cmd, cwd, **kw):
    return subprocess.run(cmd, cwd=cwd, check=True, **kw)


def export(rev, dest):
    sha = subprocess.run(["git", "rev-parse", "--verify", rev + "^{commit}"], cwd=ROOT,
                         check=True, capture_output=True, text=True).stdout.strip()
    os.makedirs(dest)
    archive = subprocess.Popen(["git", "archive", sha], cwd=ROOT, stdout=subprocess.PIPE)
    run(["tar", "-x", "-C", dest], cwd=dest, stdin=archive.stdout)
    if archive.wait() != 0:
        sys.exit("api-diff: git archive %s failed" % rev)
    return sha


def published(tree):
    out = run(["cargo", "metadata", "--format-version", "1", "--no-deps"], cwd=tree,
              capture_output=True, text=True).stdout
    meta = json.loads(out)
    members = set(meta["workspace_members"])
    result = {}
    for p in meta["packages"]:
        if p["id"] in members and p["publish"] != []:
            docsrs = ((p.get("metadata") or {}).get("docs") or {}).get("rs") or {}
            lib = next((t["name"] for t in p["targets"] if "lib" in t["kind"]), None)
            result[p["name"]] = (lib, docsrs.get("features", []), set(p["features"]))
    return result


def document(tree, crate, lib, features, target):
    cmd = ["cargo", "rustdoc", "-q", "-p", crate, "--lib", "--target-dir", target]
    if features:
        cmd += ["--features", ",".join(features)]
    cmd += ["--", "-Z", "unstable-options", "--output-format", "json", "-A", "rustdoc::all"]
    env = dict(os.environ, RUSTC_BOOTSTRAP="1")
    if subprocess.run(cmd, cwd=tree, env=env).returncode != 0:
        print("api-diff: rustdoc failed for %s" % crate, file=sys.stderr)
        sys.exit(2)
    with open(os.path.join(target, "doc", lib + ".json"), encoding="utf-8") as f:
        return json.load(f)


class Api:
    """The public items of one crate's rustdoc JSON, one line each."""

    def __init__(self, doc):
        self.index = doc["index"]
        self.paths = doc["paths"]
        self.lines = set()
        self.seen = set()
        root = self.item(doc["root"])
        self.module(root, root["name"])

    def item(self, i):
        return self.index.get(str(i))

    def name_of(self, i, fallback):
        p = self.paths.get(str(i)) if i is not None else None
        return "::".join(p["path"]) if p else fallback

    # -- types ------------------------------------------------------------
    def args(self, a):
        if not a:
            return ""
        if "angle_bracketed" in a:
            ab = a["angle_bracketed"]
            parts = []
            for g in ab.get("args", []):
                if "type" in g:
                    parts.append(self.ty(g["type"]))
                elif "lifetime" in g:
                    parts.append(g["lifetime"])
                elif "const" in g:
                    parts.append(json.dumps(g["const"], sort_keys=True))
                else:
                    parts.append("_")
            for c in ab.get("constraints", []):
                parts.append(c.get("name", "?") + "=" + json.dumps(c.get("binding"), sort_keys=True)[:80])
            return "<" + ", ".join(parts) + ">" if parts else ""
        if "parenthesized" in a:
            p = a["parenthesized"]
            out = self.ty(p["output"]) if p.get("output") else "()"
            return "(" + ", ".join(self.ty(t) for t in p["inputs"]) + ") -> " + out
        return ""

    def path(self, p):
        return self.name_of(p.get("id"), p.get("path", "?")) + self.args(p.get("args"))

    def bound(self, b):
        if isinstance(b, dict) and "trait_bound" in b:
            return self.path(b["trait_bound"]["trait"])
        if isinstance(b, dict) and "outlives" in b:
            return b["outlives"]
        return json.dumps(b, sort_keys=True)

    def ty(self, t):
        if t is None:
            return "()"
        if isinstance(t, str):
            return t
        (k, v), = t.items()
        if k == "resolved_path":
            return self.path(v)
        if k in ("generic", "primitive"):
            return v
        if k == "borrowed_ref":
            return "&" + (v["lifetime"] + " " if v.get("lifetime") else "") + ("mut " if v["is_mutable"] else "") + self.ty(v["type"])
        if k == "raw_pointer":
            return "*" + ("mut " if v["is_mutable"] else "const ") + self.ty(v["type"])
        if k == "tuple":
            return "(" + ", ".join(self.ty(x) for x in v) + ")"
        if k == "slice":
            return "[" + self.ty(v) + "]"
        if k == "array":
            return "[" + self.ty(v["type"]) + "; " + str(v["len"]) + "]"
        if k == "impl_trait":
            return "impl " + " + ".join(self.bound(b) for b in v)
        if k == "dyn_trait":
            return "dyn " + " + ".join(self.path(x["trait"]) for x in v["traits"]) + (" + " + v["lifetime"] if v.get("lifetime") else "")
        if k == "qualified_path":
            tr = self.path(v["trait"]) if v.get("trait") else "_"
            return "<" + self.ty(v["self_type"]) + " as " + tr + ">::" + v["name"]
        if k == "function_pointer":
            sig = v["sig"]
            return "fn(" + ", ".join(self.ty(x[1]) for x in sig["inputs"]) + ") -> " + self.ty(sig.get("output"))
        return json.dumps(t, sort_keys=True)

    def generics(self, g):
        if not g:
            return ""
        ps = []
        for p in g.get("params", []):
            kind = p.get("kind", {})
            if "type" in kind:
                if kind["type"].get("is_synthetic"):
                    continue
                bs = kind["type"].get("bounds", [])
                ps.append(p["name"] + (": " + " + ".join(self.bound(b) for b in bs) if bs else ""))
            elif "const" in kind:
                ps.append("const " + p["name"] + ": " + self.ty(kind["const"]["type"]))
            else:
                ps.append(p["name"])
        where = []
        for w in g.get("where_predicates", []):
            if "bound_predicate" in w:
                bp = w["bound_predicate"]
                where.append(self.ty(bp["type"]) + ": " + " + ".join(self.bound(b) for b in bp["bounds"]))
            else:
                where.append(json.dumps(w, sort_keys=True))
        return ("<" + ", ".join(ps) + ">" if ps else "") + (" where " + ", ".join(where) if where else "")

    def fn(self, name, f):
        h = f.get("header", {})
        pre = ("const " if h.get("is_const") else "") + ("async " if h.get("is_async") else "") + ("unsafe " if h.get("is_unsafe") else "")
        sig = f["sig"]
        ins = ", ".join(n + ": " + self.ty(t) for n, t in sig["inputs"])
        out = " -> " + self.ty(sig["output"]) if sig.get("output") is not None else ""
        return pre + "fn " + name + self.generics(f.get("generics")) + "(" + ins + ")" + out

    # -- items ------------------------------------------------------------
    def add(self, line):
        self.lines.add(line)

    def module(self, m, path):
        if m["id"] in self.seen:
            return
        self.seen.add(m["id"])
        for i in m["inner"]["module"]["items"]:
            it = self.item(i)
            if it is not None and it.get("visibility") == "public":
                self.public(it, path)

    def public(self, it, path, name=None):
        (kind, v), = it["inner"].items()
        name = name or it.get("name")
        here = path + "::" + name if name else path
        if kind == "module":
            self.add("mod " + here)
            self.module(it, here)
        elif kind == "use":
            target = self.item(v["id"]) if v.get("id") is not None else None
            if v.get("is_glob"):
                if target is not None and "module" in target["inner"]:
                    for i in target["inner"]["module"]["items"]:
                        t = self.item(i)
                        if t is not None and t.get("visibility") == "public":
                            self.public(t, path)
                else:
                    self.add("use " + path + "::" + v["source"] + "::*")
            elif target is not None:
                self.public(target, path, v["name"])
            else:
                self.add("use " + path + "::" + v["name"] + " = " + v["source"])
        elif kind == "function":
            self.add(self.fn(here, v))
        elif kind == "struct":
            k = v["kind"]
            if k == "unit":
                body = ";"
            elif "tuple" in k:
                body = "(" + ", ".join(self.field(f) if f is not None else "_" for f in k["tuple"]) + ")"
            else:
                fs = [f for f in (self.field(i, True) for i in k["plain"]["fields"]) if f]
                fs += [".."] if k["plain"].get("has_stripped_fields") else []
                body = " { " + ", ".join(fs) + " }"
            self.add("struct " + here + self.generics(v.get("generics")) + body)
            self.impls(v.get("impls", []), here)
        elif kind == "union":
            self.add("union " + here + self.generics(v.get("generics")))
            self.impls(v.get("impls", []), here)
        elif kind == "enum":
            vs = []
            for i in v["variants"]:
                var = self.item(i)
                vk = var["inner"]["variant"]["kind"]
                if vk == "plain":
                    vs.append(var["name"])
                elif "tuple" in vk:
                    vs.append(var["name"] + "(" + ", ".join(self.field(f) if f is not None else "_" for f in vk["tuple"]) + ")")
                else:
                    vs.append(var["name"] + " { " + ", ".join(self.field(f, True) for f in vk["struct"]["fields"]) + " }")
            self.add("enum " + here + self.generics(v.get("generics")) + " { " + ", ".join(vs) + (", .." if v.get("has_stripped_variants") else "") + " }")
            self.impls(v.get("impls", []), here)
        elif kind == "trait":
            self.add(("unsafe " if v.get("is_unsafe") else "") + "trait " + here + self.generics(v.get("generics")))
            for i in v["items"]:
                self.assoc(self.item(i), here)
        elif kind == "type_alias":
            self.add("type " + here + self.generics(v.get("generics")) + " = " + self.ty(v["type"]))
        elif kind == "constant":
            self.add("const " + here + ": " + self.ty(v["type"]))
        elif kind == "static":
            self.add("static " + ("mut " if v.get("is_mutable") else "") + here + ": " + self.ty(v["type"]))
        elif kind in ("macro", "proc_macro"):
            self.add("macro " + here)
        elif kind in ("trait_alias", "extern_type", "primitive"):
            self.add(kind + " " + here)

    def field(self, i, named=False):
        f = self.item(i)
        # a variant's fields are as visible as their enum (rustdoc: "default")
        if f is None or f.get("visibility") not in ("public", "default"):
            return None if named else "_"
        t = self.ty(f["inner"]["struct_field"])
        return f["name"] + ": " + t if named else t

    def assoc(self, it, owner):
        if it is None:
            return
        (kind, v), = it["inner"].items()
        here = owner + "::" + it["name"]
        if kind == "function":
            self.add(self.fn(here, v))
        elif kind == "assoc_type":
            self.add("type " + here)
        elif kind == "assoc_const":
            self.add("const " + here + ": " + self.ty(v["type"]))

    def impls(self, ids, owner):
        for i in ids:
            im = self.item(i)
            if im is None:
                continue
            v = im["inner"]["impl"]
            if v.get("is_synthetic") or v.get("blanket_impl") is not None:
                continue
            if v.get("trait") is not None:
                self.add("impl " + ("!" if v.get("is_negative") else "") + self.path(v["trait"]) + " for " + self.ty(v["for"]) + self.generics(v.get("generics")))
                continue
            for j in v["items"]:
                m = self.item(j)
                if m is not None and m.get("visibility") == "public":
                    self.assoc(m, owner)


def tree_of(rev, scratch):
    tree = os.path.join(scratch, rev.replace("/", "_"))
    export(rev, tree)
    return tree, published(tree)


def api_of(tree, pubs, crates, features_from, scratch):
    """Each crate's lines at TREE, documented with the features FEATURES_FROM
    (the newer commit's published set) names for it that exist here."""
    out = {}
    for c in crates:
        if c not in pubs:
            out[c] = None
            continue
        lib, _, defined = pubs[c]
        if lib is None:
            # a command alone (weft-xml): its interface is the command line
            out[c] = ["(no library: a command)"]
            continue
        features = [f for f in features_from.get(c, pubs[c])[1] if f in defined]
        target = os.environ.get("API_DIFF_TARGET") or os.path.join(scratch, "target")
        doc = document(tree, c, lib, features, target)
        out[c] = sorted(Api(doc).lines)
    return out


def main(argv):
    check = "--check" in argv
    argv = [a for a in argv if a != "--check"]
    if len(argv) >= 2 and argv[0] == "--list":
        with tempfile.TemporaryDirectory(prefix="api-diff.") as scratch:
            tree, pubs = tree_of(argv[1], scratch)
            for c, lines in api_of(tree, pubs, argv[2:] or sorted(pubs), pubs, scratch).items():
                for l in lines or ["(not a published crate at this commit)"]:
                    print(c + "  " + l)
        return 0
    if len(argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    old, new, crates = argv[0], argv[1], argv[2:]
    with tempfile.TemporaryDirectory(prefix="api-diff.") as scratch:
        ta, pa = tree_of(old, scratch)
        tb, pb = tree_of(new, scratch)
        want = crates or sorted(set(pa) | set(pb))
        a = api_of(ta, pa, want, pb, scratch)
        b = api_of(tb, pb, want, pb, scratch)
    changed = 0
    for c in sorted(set(a) | set(b)):
        la, lb = a.get(c), b.get(c)
        if la is None or lb is None:
            print("%s: %s" % (c, "new at " + new if la is None else "gone at " + new))
            changed += 1
            continue
        sa, sb = set(la), set(lb)
        gone, new_ = sorted(sa - sb), sorted(sb - sa)
        print("%s: %d public items, %d removed or changed, %d added or changed" % (c, len(lb), len(gone), len(new_)))
        for l in gone:
            print("  - " + l)
        for l in new_:
            print("  + " + l)
        changed += len(gone) + len(new_)
    print("api-diff %s..%s: %d lines changed" % (old, new, changed))
    return 1 if check and changed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
