#!/usr/bin/env python3
"""Values of the programs before and after `legacy` is moved to `acme` in m.cpp (d.h is read-only).

  run.py                values with each compiler found
  run.py --slip <slip>  also what `slip migrate run --closed-world` publishes, in three modes
  run.py --only <start of a name>
"""
import json, os, shutil, subprocess, sys, tempfile
HERE = os.path.dirname(os.path.abspath(__file__)); P = os.path.join(HERE, "programs")
SLIP = os.path.abspath(sys.argv[sys.argv.index("--slip") + 1]) if "--slip" in sys.argv else None
CC = [c for c in ("clang++-19", "clang++-22", "g++-13", "g++-14") if shutil.which(c)]
MODES = {"engine": ["--judged-control", "--judge-rounds", "40"], "ladders": ["--site-ladders", "--judge-rounds", "20"], "ordinary": []}

def run(cmd, cwd, **k):
    return subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, **k)

def value(src, cc, std):
    with tempfile.TemporaryDirectory() as t:
        r = run([cc, f"-std=c++{std}", "-Idep", "own/m.cpp", "-o", t + "/x"], src)
        return str(run([t + "/x"], t).returncode) if r.returncode == 0 else "does not compile"

def lay(top, name, post=False):
    os.makedirs(top + "/own"); os.makedirs(top + "/dep")
    shutil.copy(f"{P}/{name}/d.h", top + "/dep/d.h")
    text = open(f"{P}/{name}/m.cpp").read()
    open(top + "/own/m.cpp", "w").write(text.replace("legacy", "acme") if post else text)

ONLY = sys.argv[sys.argv.index("--only") + 1] if "--only" in sys.argv else ""
for name in sorted(n for n in os.listdir(P) if n.startswith(ONLY)):
    source = open(f"{P}/{name}/m.cpp").read()
    for std in (20, 23) if "requires" in source else (17, 20, 23):
        with tempfile.TemporaryDirectory() as t:
            lay(t + "/a", name); lay(t + "/b", name, True)
            print(name, f"C++{std}", " ".join(f"{c}:{value(t + '/a', c, std)}->{value(t + '/b', c, std)}" for c in CC), flush=True)
            for mode, options in MODES.items() if SLIP else ():
                w = t + "/" + mode; lay(w + "/src", name); s = w + "/src"
                json.dump([{"directory": s, "file": "own/m.cpp", "arguments": ["clang++-19", f"-std=c++{std}", "-Idep", "-c", "own/m.cpp", "-o", "m.o"]}], open(w + "/cdb.json", "w"))
                run([SLIP, "migrate", "run", "--closed-world", "--db", w + "/cdb.json", "--from", "legacy", "--to", "acme", "--owned", s + "/own", "--readonly", s + "/dep", "--store", w + "/st", "-j", "2", "--patch", w + "/p", "--summary", w + "/q", "--relative-to", s] + options, w, env=dict(os.environ, SLIP_HARNESS="1"))
                patch = open(w + "/p").read() if os.path.exists(w + "/p") else ""
                same = ""
                if patch:
                    run(["patch", "-p0", "-s"], s, input=patch)
                    same = " " + " ".join(f"{c}:{value(s, c, std)}" for c in CC)
                print("   ", mode, "published" + same if patch else "not published", flush=True)
