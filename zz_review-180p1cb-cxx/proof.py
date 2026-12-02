#!/usr/bin/env python3
"""clang 19 proofs for review-180p1c probes: count of `dep_f` in -E -P of main.cpp,
here (files as written) | dep (owned files replaced by the dependency's variants)."""
import os, subprocess, sys, shutil
ROOT = os.path.dirname(os.path.abspath(__file__))
OWN = "#pragma once\nnamespace acme { struct T { int v; }; }\n"
MAIN = '#include "own/own.h"\n#include "dep/dep.h"\nint u(acme::T* p) { return p->v; }\n'
HMAIN = '#include "own/hooks.h"\n#include "own/own.h"\n#include "dep/dep.h"\nint u(acme::T* p) { return p->v; }\n'
TAIL = '#include "../own/own.h"\nint dep_f(acme::T*);\n#endif\nnamespace dep_ns { void k(); }\n'
def push(n): return f'#pragma push_macro("{n}")\n'
def pop(n): return f'#pragma pop_macro("{n}")\n'
CASES = {}
def case(name, head, extra=(), main=None, dep=(), argv=(), whole=False, dep_argv=None):
    files = {"own/own.h": OWN, "dep/dep.h": head if whole else head + TAIL, "main.cpp": main or MAIN}
    files.update(dict(extra))
    CASES[name] = (files, dict(dep), list(argv), list(argv if dep_argv is None else dep_argv))
def count(d, argv):
    r = subprocess.run(["clang++-19", "-E", "-P", "-std=c++20", "-w", *argv, "main.cpp"], cwd=d, capture_output=True, text=True)
    n = str(r.stdout.count("dep_f("))
    return n if r.returncode == 0 else n + "(err)"
def run(name):
    files, dep, argv, dargv = CASES[name]
    out = []
    for side, over, av in (("here", {}, argv), ("dep", dep, dargv)):
        d = os.path.join(ROOT, "t", name, side)
        shutil.rmtree(d, ignore_errors=True)
        for p, t in {**files, **over}.items():
            os.makedirs(os.path.dirname(os.path.join(d, p)) or d, exist_ok=True)
            open(os.path.join(d, p), "w").write(t)
        out.append(count(d, av))
    print(f"{name:10} here {out[0]} | dep {out[1]}")
exec(open(os.path.join(ROOT, "cases.py")).read())
for n in (sys.argv[1:] or CASES):
    run(n)
