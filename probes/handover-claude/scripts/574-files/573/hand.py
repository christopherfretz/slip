#!/usr/bin/env python3
"""hand.py <slip> <out dir>: question (2). Hand-made images of k01-static-assert and s1-silent-rebind:
moved = both openings renamed; held = only the mover's opening renamed. clang, then `slip verify --post`
with the hand-written declared table (`stayer` line for the held unit is not writable: see the stale row)."""
import json, pathlib, shutil, subprocess, sys
here = pathlib.Path(__file__).parent; slip, out = sys.argv[1], pathlib.Path(sys.argv[2])
def sh(a): p = subprocess.run([str(x) for x in a], capture_output=True, text=True); return p.returncode, p.stdout + p.stderr
for case in ("k01-static-assert", "s1-silent-rebind"):
    for image in ("moved", "held"):
        root = out / f"{case}-{image}"
        if root.exists(): shutil.rmtree(root)
        src, post, st = root / "src", root / "post", root / "store"
        shutil.copytree(here / "cases" / case, src); shutil.copytree(src, post)
        t = (src / "a.cpp").read_text(); new = "namespace legacy { int unrelated"
        t = t.replace("namespace legacy {", "namespace acme {") if image == "moved" else t.replace(new, new.replace("legacy", "acme"))
        (post / "a.cpp").write_text(t)
        cdb = src / "compile_commands.json"
        cdb.write_text(json.dumps([{"directory": str(src), "file": str(src / "a.cpp"), "arguments": ["/usr/bin/clang++-19", "-std=c++20", f"-I{src}", "-c", str(src / "a.cpp")]}]))
        c, o = sh(["clang++-19", "-std=c++20", "-fsyntax-only", post / "a.cpp"])
        print(f"== {case} {image}: clang exit {c}", *[l for l in o.splitlines() if "error" in l][:2], sep="\n     ")
        own = ["--owned", src, "--readonly", src / "dep"]
        c, o = sh([slip, "parse", "-j", "1", "--db", cdb, "--store", st, *own]); plan = next(l[5:].strip() for l in o.splitlines() if l.startswith("plan "))
        (root / "rule.txt").write_text("relocate legacy => :: acme\n")
        c, o = sh([slip, "declare", "--plan", plan, "--store", st, "--from", root / "rule.txt", "--out", root / "d.decl", *own, "--root", src, "--post", post])
        if c: print("   declare", c, o[-400:])
        c, o = sh([slip, "verify", "--round", "1", "--findings", "100", "-j", "1", "--plan", plan, "--store", st, "--declared", root / "d.decl", "--root", src, "--post", post, "--strict-patterns"])
        print(f"   verify exit {c}")
        for l in o.splitlines():
            if l.startswith(("finding ", "  field", "  pre", "  post", "stale", "  left", "verdict", "slip:", "exemption")) or (l.startswith("observer ") and not l.endswith(" 0")): print("    ", l[:260])
