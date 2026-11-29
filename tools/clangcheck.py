#!/usr/bin/env python3
"""clangcheck.py DIR... : for each probe dir, compile side A and side B with clang++-19 -std=c++20 -fsyntax-only.
__typeof_unqual__(X) is rewritten to UQ<X> (template <class Q> using UQ = __typeof_unqual__(Q);) since clang 19 cannot parse it in a type-id position."""
import subprocess, sys, os, tempfile
def rewrite(src):
    out, i, key = [], 0, "__typeof_unqual__("
    while True:
        j = src.find(key, i)
        if j < 0:
            out.append(src[i:]); break
        out.append(src[i:j]); k = j + len(key); depth = 1; m = k
        while depth:
            if src[m] == "(": depth += 1
            elif src[m] == ")": depth -= 1
            m += 1
        out.append("UQ<" + rewrite(src[k:m-1]) + ">"); i = m
    return "".join(out)
tmp = tempfile.mkdtemp(prefix="cc106c-", dir="/Volumes/AgentWork/slip-helper/.build/review-106/c")
for d in sys.argv[1:]:
    src = open(os.path.join(d, "t.cpp")).read().replace('#include "side.h"', "template <class Q> using UQ = __typeof_unqual__(Q);")
    src = rewrite(src).replace("template <class Q> using UQ = UQ<Q>;", "template <class Q> using UQ = __typeof_unqual__(Q);")
    for f in os.listdir(d):
        if f.endswith(".h"):
            open(os.path.join(tmp, f), "w").write(rewrite(open(os.path.join(d, f)).read()))
    p = os.path.join(tmp, "t.cpp"); open(p, "w").write(src)
    res = []
    for side, extra in (("A", []), ("B", ["-DB"])):
        r = subprocess.run(["clang++-19", "-std=c++20", "-fsyntax-only", "-w", "-I", tmp] + extra + [p], capture_output=True, text=True)
        res.append(f"{side}:{'ok' if r.returncode == 0 else 'FAIL ' + r.stderr.strip().splitlines()[0]}")
    print(os.path.basename(d.rstrip('/')), *res)
