#!/usr/bin/env python3
"""review-247 clang 19 proofs: count of `dep_f(` in -E -P of main.cpp, here | dep.
CASES=<file> selects the case file; args select cases. links: (path, target) symlinks."""
import os, subprocess, sys, shutil
ROOT = os.path.dirname(os.path.abspath(__file__))
OWN = "#pragma once\nnamespace acme { struct T { int v; }; }\n"
MAIN = '#include "own/own.h"\n#include "dep/dep.h"\nint u(acme::T* p) { return p->v; }\n'
HMAIN = '#include "own/hooks.h"\n#include "own/own.h"\n#include "dep/dep.h"\nint u(acme::T* p) { return p->v; }\n'
TAIL = '#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n'
def push(n): return f'#pragma push_macro("{n}")\n'
def pop(n): return f'#pragma pop_macro("{n}")\n'
CASES = {}
def case(name, head, extra=(), main=None, dep=(), argv=(), whole=False, dep_argv=None, links=(), dep_links=None):
    files = {"own/own.h": OWN, "dep/dep.h": head if whole else head + TAIL, "main.cpp": main or MAIN}
    files.update(dict(extra))
    CASES[name] = (files, dict(dep), list(argv), list(argv if dep_argv is None else dep_argv),
                   list(links), list(links if dep_links is None else dep_links))
def count(d, argv):
    r = subprocess.run(["clang++-19", "-E", "-P", "-std=c++20", "-w", *argv, "main.cpp"], cwd=d, capture_output=True, text=True)
    n = str(r.stdout.count("dep_f("))
    return n if r.returncode == 0 else n + "(err:" + r.stderr.strip().splitlines()[0][:80] + ")"
def run(name):
    files, dep, argv, dargv, links, dlinks = CASES[name]
    out = []
    for side, over, av, lk in (("here", {}, argv, links), ("dep", dep, dargv, dlinks)):
        d = os.path.join(ROOT, "t", name, side)
        shutil.rmtree(d, ignore_errors=True)
        for p, t in {**files, **over}.items():
            if t is None: continue
            os.makedirs(os.path.dirname(os.path.join(d, p)) or d, exist_ok=True)
            open(os.path.join(d, p), "w").write(t)
        for p, tgt in lk:
            os.makedirs(os.path.dirname(os.path.join(d, p)) or d, exist_ok=True)
            os.symlink(tgt, os.path.join(d, p))
        out.append(count(d, av))
    print(f"{name:34} here {out[0]} | dep {out[1]}")
exec(open(os.path.join(ROOT, os.environ.get("CASES", "cases.py"))).read())
for n in (sys.argv[1:] or CASES):
    run(n)
