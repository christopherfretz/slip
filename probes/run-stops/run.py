#!/usr/bin/env python3
"""Runs `slip migrate run` on each program, beside an unrelated file zz.cpp, and
compares the program's value before and after with four compilers.

  run.py --slip <binary> [--modes engine,ladders,ordinary] [--std 17,23] [--only 1a,3d]
"""
import argparse, json, os, shutil, subprocess, tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
CC = ("clang++-19", "clang++-22", "g++-13", "g++-14")
MODES = {"engine": ["--judged-control", "--judge-rounds", "40"],
         "ladders": ["--site-ladders", "--judge-rounds", "20"], "ordinary": []}
a = argparse.ArgumentParser()
a.add_argument("--slip", required=True)
a.add_argument("--modes", default="engine")
a.add_argument("--std", default="17,23")
a.add_argument("--only", default="")
A = a.parse_args()
W = tempfile.mkdtemp()


def values(root, std, tag):
    out = []
    files = sorted("own/" + n for n in os.listdir(root + "/own") if n.endswith(".cpp"))
    for c in CC:
        exe = f"{root}/../{tag}-{c}"
        built = subprocess.run([c, f"-std=c++{std}", "-Idep", "-Iown", *files, "-o", exe], cwd=root, capture_output=True)
        out.append("no build" if built.returncode else str(subprocess.run([exe]).returncode))
    return "/".join(out)


def one(job):
    name, std, mode = job
    d = f"{W}/{name}-{std}-{mode}"
    root = d + "/src"
    shutil.copytree(f"{HERE}/programs/{name}", root)
    os.makedirs(root + "/dep", exist_ok=True)
    open(root + "/own/zz.cpp", "w").write("namespace legacy { int zz_other() { return 0; } }\n")
    units = sorted("own/" + n for n in os.listdir(root + "/own") if n.endswith(".cpp"))
    json.dump([{"directory": root, "file": u, "arguments": ["clang++-19", f"-std=c++{std}", "-Idep", "-Iown", "-c", u, "-o", u + ".o"]}
               for u in units], open(d + "/cdb.json", "w"))
    r = subprocess.run([os.path.abspath(A.slip), "migrate", "run", "--closed-world", "--db", d + "/cdb.json", "--from", "legacy",
                        "--to", "acme", "--owned", root + "/own", "--readonly", root + "/dep", "--store", d + "/st", "-j", "2",
                        "--patch", d + "/p", "--summary", d + "/q", "--relative-to", root] + MODES[mode],
                       cwd=d, capture_output=True, text=True, env=dict(os.environ, SLIP_HARNESS="1"))
    patch = open(d + "/p").read() if os.path.exists(d + "/p") else ""
    files, after = [], "-"
    if patch:
        files = sorted({l.split()[1].split("/")[-1] for l in patch.splitlines() if l.startswith("+++ ")})
        shutil.copytree(root, d + "/post")
        subprocess.run(["patch", "-p0", "-s"], cwd=d + "/post", input=patch, text=True)
        after = values(d + "/post", std, "post")
    stop = " unit_unknown" if "unit_unknown" in r.stdout + r.stderr else ""
    return f"{name:42} C++{std} {mode:8} exit {r.returncode}{stop} published: {', '.join(files) or 'nothing'}; {values(root, std, 'pre')} -> {after}"


only = [o for o in A.only.split(",") if o]
jobs = [(n, s, m) for n in sorted(os.listdir(HERE + "/programs")) if not only or n[:2] in only
        for s in A.std.split(",") for m in A.modes.split(",")]
print("values:", " / ".join(CC))
with ThreadPoolExecutor(5) as pool:
    for line in pool.map(one, jobs):
        print(line, flush=True)
shutil.rmtree(W)
