#!/usr/bin/env python3
# usage: e2e.py ROOT BIN VARIANT [extra slip options...]
import os, sys, json, subprocess, shutil, re
root, binary, variant = sys.argv[1:4]
extra = sys.argv[4:]
HEADER = """#pragma once
namespace legacy {
inline struct Common { int v; } zero{0};
template<class T> int pick(T t) { return int(t); }
inline int pick(int t) { return t; }
}
template<class T> int use(T t) { return legacy::pick(t); }
"""
VALUE = "namespace legacy { inline int value(const Common &c) { return c.v; } }\n"
AMB = '#include "common.h"\nnamespace other { namespace acme { int q(); } }\nusing namespace other;\n'

def repairs(good, bad=1):
    functions = "".join("inline int k%d() { return %d; }\n" % (n, n) for n in range(good))
    moving = "".join("struct C%d { int x; };\n" % b if b else "struct C { int x; };\n" for b in range(bad))
    ns = "namespace legacy {\n" + "".join("struct S%s { int v; };\n" % (b or "") for b in range(bad))
    files = {"common.h": HEADER + VALUE + moving + ns + functions + "}\n", "m.cpp": "int main() { return 0; }\n"}
    for b in range(bad):
        s = str(b or "")
        files["u%s.h" % s] = "inline int READ(TYPE legacy::S%s::*) { return 3; }\n" % s
        for name, before, ty in (("a" + s, AMB, "int"), ("c" + s, '#include "common.h"\n', "C" + s)):
            files[name + ".cpp"] = ('%s#define TYPE %s\n#define READ read_%s\n#include "u%s.h"\nint %s() { return read_%s(nullptr); }\n'
                                   % (before, ty, name, s, name, name))
    for n in range(good):
        files["g%d.cpp" % n] = AMB + "int g%d() { return legacy::k%d(); }\n" % (n, n)
    return files

def build(variant):
    kind, *nums = variant.split("-")
    nums = [int(x) for x in nums]
    if kind == "rep":
        return repairs(*nums), "stay legacy::Common\n"
    if kind == "dir":
        # using-directive beside what stays, and repairs
        good, bad = nums
        f = repairs(good, bad)
        for n in range(3):
            f["d%d.cpp" % n] = ('#include "common.h"\nnamespace other { namespace acme { int q(); } }\nusing namespace other;\n'
                                'using namespace legacy;\nint d%d() { Common c{%d}; return c.v + pick(1) + value(c); }\n' % (n, n))
        return f, "stay legacy::Common\n"
    if kind == "two":
        # two things that stay, each with its own readers
        good, bad = nums
        f = repairs(good, bad)
        f["common.h"] += "namespace legacy { inline struct Other { int v; } one{1}; template<class T> int sel(T t) { return int(t); } inline int sel(int t) { return t; } }\ntemplate<class T> int use2(T t) { return legacy::sel(t); }\nnamespace legacy { inline int value2(const Other &c) { return c.v; } }\n"
        for n in range(2):
            f["o%d.cpp" % n] = '#include "common.h"\nint o%d() { return use2(%dL) + use(1L); }\n' % (n, n)
        return f, "stay legacy::Common\nstay legacy::Other\n"
    raise SystemExit("unknown " + variant)

files, steps = build(variant)
src = root + "/src"; out = root + "/out"
for d in (src, out):
    if os.path.exists(d):
        shutil.rmtree(d)
os.makedirs(src + "/dep"); os.makedirs(out)
for n, t in files.items():
    open(src + "/" + n, "w").write(t)
db = [{"directory": src, "file": src + "/" + n, "arguments": ["/usr/bin/clang++-19", "-std=c++20", "-I" + src, "-c", src + "/" + n]}
      for n in sorted(files) if n.endswith(".cpp")]
open(src + "/compile_commands.json", "w").write(json.dumps(db))
open(root + "/policy", "w").write(steps)
cmd = [binary, "migrate", "run", "--from", "legacy", "--to", "acme", "--judged-control", "--closed-world",
       "--outcome-digest", "only", "--memory", "0", "-j", "4"] + extra
for o, p in (("--policy", root + "/policy"), ("--db", src + "/compile_commands.json"), ("--owned", src),
             ("--readonly", src + "/dep"), ("--relative-to", src), ("--store", out + "/store"),
             ("--summary", out + "/summary.json"), ("--patch", out + "/final.patch"), ("--vfs", out + "/vfs.json"),
             ("--rounds-dir", out + "/rounds")):
    cmd += [o, p]
env = dict(os.environ, SLIP_HARNESS="1"); env.pop("MAKEFLAGS", None)
r = subprocess.run(cmd, capture_output=True, text=True, env=env, timeout=300)
ids = {}
def number(m):
    return ids.setdefault(m.group(0), "ID%d" % len(ids))
def measured(k):
    return k == "seconds" or k.endswith("_ns") or k.endswith("_rss_max") or k.endswith("_rss_sum")
def strip(v):
    if isinstance(v, dict):
        return {k: strip(x) for k, x in v.items() if not measured(k)}
    if isinstance(v, list):
        return [strip(x) for x in v]
    return v
res = {"code": r.returncode, "stdout": r.stdout}
for n in ("final.patch", "rounds/conflicts.json", "rounds/conflicts.txt"):
    p = out + "/" + n
    res[n] = open(p).read() if os.path.exists(p) else None
try:
    s = strip(json.load(open(out + "/summary.json")))
    res["summary"] = s
except Exception as e:
    res["summary"] = None
text = re.sub(r"\b[0-9a-f]{64}\b", number, json.dumps(res, sort_keys=True, indent=1))
open(root + "/result.json", "w").write(text)
reread = [l for l in r.stderr.splitlines() if l.startswith("slip: definition sets:")]
open(root + "/stderr.txt", "w").write(r.stderr)
trials = []
try:
    for rd in res["summary"]["rounds"]:
        for g in rd["site_ladders"]["judged_control"]["generations"]:
            trials.append([(len(t["units"]), len(t["regressed"]), len(t["exact"])) for t in g["trials"]])
except Exception as e:
    trials = str(e)
print(variant, extra, "rc", r.returncode, "reread-starts", sum(1 for l in reread if " re-read 0 of " in l), "trials", trials, "|", r.stdout.split("\n")[0][:90])
if r.returncode not in (0, 1):
    print(r.stderr[-2000:])
