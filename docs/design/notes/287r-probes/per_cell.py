#!/usr/bin/env python3
"""Prototype of the per-cell proof: one clang process per (fixture, mode).

Usage: per_cell.py ROOT JOBS [VERDICTS]
ROOT holds cases.txt and one directory per fixture (main.cpp, proof.h, headers).

Closure, by construction:
  * every (fixture, mode) is its own OS process with its own argv, cwd,
    stderr pipe and exit status; the judge reads only that process's facts;
  * clang runs with -fsyntax-only and writes no file, so no compile leaves
    anything another compile can read;
  * each fixture is staged alone under a directory whose name is drawn at
    run time, so no fixture's bytes can name another fixture's files.
Modes of one fixture stop at the first failing mode.
"""
import os, re, secrets, shutil, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
root, jobs = sys.argv[1], int(sys.argv[2])
verdicts = sys.argv[3] if len(sys.argv) > 3 else None
MODES = [("A", [], 0), ("B", ["-DB"], 0), ("PROOF", ["-DPROOF"], 0), ("PROOF+B", ["-DPROOF", "-DB"], 1)]
COMMON = ["clang++-19", "-std=c++20", "-fsyntax-only", "-ferror-limit=0", "-ftemplate-backtrace-limit=1",
          "-fno-caret-diagnostics", "-fno-color-diagnostics", "-fno-diagnostics-show-option",
          "-include", "proof.h", "main.cpp"]
BINDING = re.compile(r"(\./)?proof\.h:\d+:\d+: error: static assertion failed.*binds Base::X$")
names = open(os.path.join(root, "cases.txt")).read().split()
stage = os.path.join(root, ".stage"); os.makedirs(stage, exist_ok=True)
spawned = 0
def one(name):
    global spawned
    cell = os.path.join(stage, secrets.token_hex(16), name)
    shutil.copytree(os.path.join(root, name), cell)
    try:
        for mode, defs, want in MODES:
            r = subprocess.run([*COMMON, *defs], cwd=cell, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            spawned += 1
            lines = r.stderr.decode(errors="replace").splitlines()
            if r.returncode != want:
                return name, f"{mode}: exit {r.returncode}, expected {want}: " + next((l for l in lines if "error" in l), "")
            if want == 1:
                if any(": fatal error: " in l for l in lines):
                    return name, f"{mode}: fatal error"
                if sum(1 for l in lines if BINDING.match(l)) != 1:
                    return name, f"{mode}: expected exactly one binding error in this process"
        return name, "proved"
    finally:
        shutil.rmtree(os.path.dirname(cell))
t = time.monotonic()
with ThreadPoolExecutor(jobs) as pool:
    results = list(pool.map(one, names))
w = time.monotonic() - t
u = os.times()
if verdicts:
    with open(verdicts, "w") as f:
        for name, v in results: f.write(f"{name}: {v}\n")
bad = [(n, v) for n, v in results if v != "proved"]
for n, v in bad[:20]: print(f"{n}: {v}")
print(f"per-cell -j{jobs}: {len(names)} fixtures, {spawned} clang processes, refused {len(bad)}, "
      f"cpu {u.children_user + u.children_system:.2f} (user {u.children_user:.2f} sys {u.children_system:.2f}) wall {w:.2f}")
sys.exit(1 if bad else 0)
