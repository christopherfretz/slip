#!/usr/bin/env python3
"""hand.py <slip> <out dir>: images written by hand, given to clang (compile, link, run) and to `slip verify --post`."""
import json, os, pathlib, shutil, subprocess, sys
slip, out = sys.argv[1], pathlib.Path(sys.argv[2])
D = {}; ns = {}
exec(open(pathlib.Path(__file__).parent / "gen.py").read().split("R = pathlib")[1].split("def put")[0].split("\n", 1)[1], ns); DEP = ns["DEP"]
IN = "namespace legacy { namespace n1 { struct E { char c[1]; }; } }\n"; GE = "struct E { char c[2]; };\n"
U = "namespace %s { int user() { return sizeof(E); } }\n"; X = "namespace %s { using namespace %s; }\n"; F = "namespace legacy { int f() { return 0; } }\n"
M = "int main() { return %s::user(); }\n"
# (dep, pre a, pre b, post a, post b, kept lines)
D["entity-split: definition stays, declaration moves"] = (DEP, "namespace legacy { int e() { return 4; } }\nint g();\nint main() { return g(); }\n", "namespace legacy { int e(); int h() { return 0; } }\nint g() { return legacy::e(); }\n",
    None, "namespace acme { int e(); int h() { return 0; } }\nint g() { return acme::e(); }\n", ["kept legacy::e()"])
D["entity-split: declaration stays, definition moves"] = (DEP, "namespace legacy { int e(); }\nint main() { return legacy::e(); }\n", "namespace legacy { int e() { return 4; } }\n", None, "namespace acme { int e() { return 4; } }\n", ["kept legacy::e()"])
D["assert on both sides"] = (DEP, F + "namespace legacy { static_assert(true); }\nint main() { return 0; }\n", "namespace legacy { static_assert(true); }\n", None, "namespace acme { static_assert(true); }\n", ["kept legacy::f()"])
D["directive left behind, its user moves unqualified"] = (DEP + IN, GE + F + X % ("legacy", "n1") + X % ("legacy", "n1") + U % "legacy" + M % "legacy", None, GE + F + X % ("legacy", "n1") + X % ("legacy", "n1") + U % "acme" + M % "acme", None, ["kept legacy::f()"])
D["directive on both sides, its user moves with one"] = (DEP + IN, GE + F + X % ("legacy", "n1") + X % ("legacy", "n1") + U % "legacy" + M % "legacy", None, GE + F + X % ("legacy", "n1") + X % ("acme", "::legacy::n1") + U % "acme" + M % "acme", None, ["kept legacy::f()"])
D.clear()
g="namespace %s { inline int g() { return 0; } }\n"
D["file-scope alias of the renamed root"]=(DEP, g%"legacy"+"namespace al = legacy;\nint main() { return al::g(); }\n",None, g%"acme"+"namespace al = acme;\nint main() { return al::g(); }\n",None,[])
D["moved alias of a staying dependency namespace"]=("#pragma once\nnamespace legacy { namespace detail { inline int g() { return 0; } } }\n","namespace legacy { namespace al = detail; inline int f() { return al::g(); } }\nint main() { return legacy::f(); }\n",None,"namespace acme { namespace al = ::legacy::detail; inline int f() { return al::g(); } }\nint main() { return acme::f(); }\n",None,[])
def sh(a): p = subprocess.run([str(x) for x in a], capture_output=True, text=True); return p.returncode, p.stdout + p.stderr
def build(d, exe):
    c, o = sh(["clang++-19", "-std=c++20", "-fuse-ld=lld", f"-I{d}", *sorted(d.glob("*.cpp")), "-o", exe])
    return "runs=" + str(subprocess.run([str(exe)]).returncode) if c == 0 else "FAILS " + "; ".join(l for l in o.splitlines() if "error" in l)[:200]
for n, (name, (dep, a, b, pa, pb, kept)) in enumerate(D.items()):
    root = out / f"h{n}"
    if root.exists(): shutil.rmtree(root)
    src, post, st = root / "src", root / "post", root / "store"
    (src / "dep").mkdir(parents=True); (src / "dep/dep.h").write_text(dep)
    for f, t in (("a.cpp", a), ("b.cpp", b)):
        if t: (src / f).write_text('#include "dep/dep.h"\n' + t)
    shutil.copytree(src, post)
    for f, t in (("a.cpp", pa), ("b.cpp", pb)):
        if t: (post / f).write_text('#include "dep/dep.h"\n' + t)
    cdb = src / "compile_commands.json"
    cdb.write_text(json.dumps([{"directory": str(src), "file": str(t), "arguments": ["/usr/bin/clang++-19", "-std=c++20", f"-I{src}", "-c", str(t)]} for t in sorted(src.glob("*.cpp"))]))
    print(f"== {name}\n   before {build(src, root / 'pre')}; after {build(post, root / 'postx')}")
    own = ["--owned", src, "--readonly", src / "dep"]
    c, o = sh([slip, "parse", "-j", "1", "--db", cdb, "--store", st, *own]); plan = next(l[5:].strip() for l in o.splitlines() if l.startswith("plan "))
    (root / "rule.txt").write_text("relocate legacy => :: acme\n" + "\n".join(kept) + "\n")
    c, o = sh([slip, "declare", "--plan", plan, "--store", st, "--from", root / "rule.txt", "--out", root / "d.decl", *own, "--root", src, "--post", post])
    if c: print("   declare", c, o[-500:])
    c, o = sh([slip, "verify", "--round", "1", "--findings", "100", "-j", "1", "--plan", plan, "--store", st, "--declared", root / "d.decl", "--root", src, "--post", post, "--report", root / "r.json"])
    r = json.loads((root / "r.json").read_text()) if (root / "r.json").exists() else {}
    print(f"   verify exit {c} {r.get('verdict')} observers", {k: v for k, v in r.get("observers", {}).items() if v and k not in ("plan", "selected")}, "findings", r.get("findings", {}).get("total"))
    for s in r.get("agreement", {}).get("stale", []): print("   stale", pathlib.Path(s["main"]).name, "direct", s["direct"], "kept_via", s["kept_via"], [e["name"] for e in s["entities"]])
    for g in r.get("findings", {}).get("groups", [])[:4]: print("   finding", json.dumps(g)[:260])
    if not r: print(o[-600:])
