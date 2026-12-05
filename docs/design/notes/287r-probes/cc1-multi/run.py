#!/usr/bin/env python3
"""Probe: does one `clang -cc1` process with several inputs keep the inputs
independent? For each pair, compare a2 alone with a2 after a1 in one process.
The cc1 line is the one clang's own driver prints with -###."""
import os, re, shlex, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
flags = ["-std=c++20", "-fsyntax-only", "-ferror-limit=0", "-fno-caret-diagnostics", "-fno-color-diagnostics", "-Werror=macro-redefined"]
def cc1(d, files):
    line = shlex.split(subprocess.run(["clang++-19", *flags, "-###", files[0]], cwd=d, capture_output=True).stderr.decode().strip().splitlines()[-1])
    r = subprocess.run(line + files[1:], cwd=d, capture_output=True)
    return r.returncode, r.stderr.decode()
for name in sorted(os.listdir(here)):
    d = os.path.join(here, name)
    if not os.path.isdir(d): continue
    alone_rc, alone = cc1(d, ["a2.cpp"])
    both_rc, both = cc1(d, ["a1.cpp", "a2.cpp"])
    a2 = lambda text: sorted(l for l in text.splitlines() if l.startswith("a2.cpp") or l.startswith("./once.h"))
    same = a2(alone) == a2(both)
    print(f"{name:12} a2 alone exit {alone_rc}, after a1 exit {both_rc}: a2 diagnostics {'SAME' if same else 'DIFFER'}")
    if not same:
        print("   alone:", a2(alone)); print("   after:", a2(both))
