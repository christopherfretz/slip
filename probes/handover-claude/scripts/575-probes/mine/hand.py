#!/usr/bin/env python3
"""hand575.py <slip> <out dir> [case prefix...]: images written by hand (cases.py), given to clang (compile, link, run)
and to `slip verify --post`. Prints one block per case and writes report.json under <out>/<case>."""
import json, os, pathlib, shutil, subprocess, sys
here = pathlib.Path(__file__).parent; sys.path.insert(0, str(here)); from attack import C
slip, out = os.path.abspath(sys.argv[1]), pathlib.Path(sys.argv[2]).resolve(); want = sys.argv[3:]
def sh(a): p = subprocess.run([str(x) for x in a], capture_output=True, text=True, errors="replace"); return p.returncode, p.stdout, p.stderr
def build(d, exe):
    c, o, e = sh(["clang++-19", "-std=c++20", "-w", "-fuse-ld=lld", f"-I{d}", d / "a.cpp", "-o", exe])
    return "runs=" + str(subprocess.run([str(exe)]).returncode) if c == 0 else "REJECTED " + "; ".join(l.split("error: ")[-1] for l in e.splitlines() if "error" in l)[:160]
for name, (dep, a, b, kept) in C.items():
    if want and not any(name.startswith(w) for w in want): continue
    root = out / name
    if root.exists(): shutil.rmtree(root)
    src, post, st = root / "src", root / "post", root / "store"
    for d, t in ((src, a), (post, b)):
        (d / "dep").mkdir(parents=True); (d / "dep/dep.h").write_text(dep); (d / "a.cpp").write_text(t)
    cdb = src / "compile_commands.json"
    cdb.write_text(json.dumps([{"directory": str(src), "file": str(src / "a.cpp"), "arguments": ["/usr/bin/clang++-19", "-std=c++20", f"-I{src}", "-c", str(src / "a.cpp")]}]))
    print(f"== {name}: before {build(src, root / 'pre')}; after {build(post, root / 'postx')}")
    own = ["--owned", src, "--readonly", src / "dep"]
    c, o, e = sh([slip, "parse", "-j", "1", "--db", cdb, "--store", st, *own])
    plan = next((l[5:].strip() for l in o.splitlines() if l.startswith("plan ")), None)
    if c or not plan: print("   parse", c, (o + e)[-400:]); continue
    (root / "plan").write_text(plan)
    (root / "rule.txt").write_text("relocate llvm => :: mason\n" + "".join(k + "\n" for k in kept))
    c, o, e = sh([slip, "declare", "--plan", plan, "--store", st, "--from", root / "rule.txt", "--out", root / "d.decl", *own, "--root", src, "--post", post])
    if c: print("   declare", c, (o + e)[-500:])
    c, o, e = sh([slip, "verify", "--round", "1", "--findings", "1000", "-j", "1", "--plan", plan, "--store", st, "--declared", root / "d.decl", "--root", src, "--post", post, "--report", root / "report.json"])
    (root / "verify.log").write_text(o + "\n--- stderr\n" + e)
    r = json.loads((root / "report.json").read_text()) if (root / "report.json").exists() else {}
    if not r: print(f"   verify exit {c}", (o + e)[-500:]); continue
    print(f"   verify exit {c}", r.get("verdict"), {k: v for k, v in r.get("observers", {}).items() if v and k not in ("plan", "selected")})
    for l in o.splitlines(): 
        if any(w in l for w in ("not waived", "finding", "changed", "indeterminate", "only", "attempt", "unplaced", "by outcome", "reject", "error")): print("     ", l[:230])
