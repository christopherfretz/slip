#!/usr/bin/env python3
"""Review-245 probe judge: slip migrate run -> clang 19 (compile+run) -> slip verify.

usage: judge.py <slip-bin> <case-dir> [<work-root>]
case-dir holds src/*.cpp|*.h (owned; mains = *.cpp), optional src/dep/ (read-only),
optional policy.txt, optional from/to (files with one line each; default legacy/acme).
Prints per unit: edited, refusals, pre exit, post exit, verify state, and WA flag.
"""
import json
import os
import shutil
import subprocess
import sys

slip, case = sys.argv[1], os.path.abspath(sys.argv[2])
work_root = sys.argv[3] if len(sys.argv) > 3 else "/build/slip-helper/zz-review-245/judge"
name = os.path.basename(case.rstrip("/"))
work = os.path.join(work_root, name)
if os.path.isdir(work):
    shutil.rmtree(work)
os.makedirs(work)
src = os.path.join(work, "src")
shutil.copytree(os.path.join(case, "src"), src)
dep = os.path.join(src, "dep")
has_dep = os.path.isdir(dep)
frm = open(os.path.join(case, "from")).read().strip() if os.path.exists(os.path.join(case, "from")) else "legacy"
to = open(os.path.join(case, "to")).read().strip() if os.path.exists(os.path.join(case, "to")) else "acme"
mains = sorted(f for f in os.listdir(src) if f.endswith(".cpp"))
CXX = "clang++-19"
cdb = [
    {"directory": src, "file": os.path.join(src, f),
     "arguments": [f"/usr/bin/{CXX}", "-std=c++20", f"-I{src}", "-c", os.path.join(src, f)]}
    for f in mains
]
json.dump(cdb, open(os.path.join(src, "compile_commands.json"), "w"))
env = dict(os.environ)
env["SLIP_HARNESS"] = "1"


def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, env=env, **kw)


def build_run(tu, overlay=None, tag="pre", cxx=CXX):
    exe = os.path.join(work, f"{os.path.basename(tu)}.{tag}.{cxx}.out")
    cmd = [cxx, "-std=c++20", f"-I{src}", "-o", exe, tu]
    if overlay:
        cmd[1:1] = ["-ivfsoverlay", overlay]
    c = run(cmd)
    if c.returncode != 0:
        err = next((l for l in c.stderr.splitlines() if "error" in l), c.stderr[:200])
        return f"CE({err.strip()[:160]})"
    r = run([exe])
    return str(r.returncode)


pre = {f: build_run(os.path.join(src, f)) for f in mains}
store = os.path.join(work, "store")
vstore = os.path.join(work, "vstore")
args = [slip, "migrate", "run", "--db", os.path.join(src, "compile_commands.json"),
        "--from", frm, "--to", to, "--owned", src]
if has_dep:
    args += ["--readonly", dep]
args += ["--store", store, "--patch", os.path.join(work, "final.patch"),
         "--vfs", os.path.join(work, "vfs.json"), "--declared", os.path.join(work, "d.decl"),
         "--rounds-dir", os.path.join(work, "rounds"), "--summary", os.path.join(work, "summary.json"),
         "--relative-to", src, "-j", "1"]
pol = os.path.join(case, "policy.txt")
if os.path.exists(pol):
    args += ["--policy", pol]
m = run(args)
if m.returncode != 0:
    print(f"[{name}] migrate run failed {m.returncode}\n{m.stdout[-2000:]}\n{m.stderr[-3000:]}")
    sys.exit(2)
summary = json.load(open(os.path.join(work, "summary.json")))
units = summary["units"]
edited = [u for u in units if u.get("edited")]
post = {}
vfs = os.path.join(work, "vfs.json")
for u in units:
    f = os.path.basename(u["main_path"])
    post[f] = build_run(os.path.join(src, f), vfs, "post") if u.get("edited") else "-"
vstate = {}
if edited and summary.get("overlay"):
    pargs = [slip, "parse", "--db", os.path.join(src, "compile_commands.json"), "--store", vstore,
             "--owned", src]
    if has_dep:
        pargs += ["--readonly", dep]
    pargs += ["-j", "1"]
    p = subprocess.run(pargs, capture_output=True, text=True)
    plan = next(l[5:].strip() for l in p.stdout.splitlines() if l.startswith("plan "))
    os.makedirs(os.path.join(vstore, "blobs"), exist_ok=True)
    os.makedirs(os.path.join(vstore, "overlays"), exist_ok=True)
    for b in os.listdir(os.path.join(store, "blobs")):
        d = os.path.join(vstore, "blobs", b)
        if not os.path.exists(d):
            shutil.copy(os.path.join(store, "blobs", b), d)
    ov = summary["overlay"]
    shutil.copy(os.path.join(store, "overlays", f"{ov}.ovly"), os.path.join(vstore, "overlays", f"{ov}.ovly"))
    sel = os.path.join(work, "sel")
    open(sel, "w").write("\n".join(u["observer"] for u in edited) + "\n")
    rep = os.path.join(work, "verify.json")
    v = run([slip, "verify", "--plan", plan, "--round", "1", "--store", vstore, "--declared",
             os.path.join(work, "d.decl"), "--overlay", ov, "--findings", "100000", "--locate", "16",
             "--harness-selection", sel, "--report", rep, "-j", "1"])
    r = json.load(open(rep))
    acc = set(r.get("accepting_observers", []))
    nv = {e.get("main"): e for e in r.get("not_verified", [])}
    for u in edited:
        mp = u["main_path"]
        e = next((e for k, e in nv.items() if k and mp.endswith(os.path.basename(k))), None)
        if u["observer"] in acc:
            vstate[os.path.basename(mp)] = "accepted"
        elif e:
            vstate[os.path.basename(mp)] = e.get("state", "?")
        else:
            vstate[os.path.basename(mp)] = f"exit{v.returncode}"
    open(os.path.join(work, "verify.out"), "w").write(v.stdout + v.stderr)
print(f"[{name}] rounds={summary.get('rounds_run')} stop={summary.get('stop_reason')}")
wa = False
for u in units:
    f = os.path.basename(u["main_path"])
    vs = vstate.get(f, "-")
    reasons = u.get("final_refusal_reasons") if u.get("edited") else u.get("refusal_reasons")
    flag = ""
    if vs == "accepted" and (post[f] != pre[f]):
        flag = "  <<< WA (verify accepts, post differs)"
        wa = True
    print(f"  {f}: edited={u.get('edited')} refusals={reasons} pre={pre[f]} post={post[f]} verify={vs}{flag}")
patch = os.path.join(work, "final.patch")
if os.path.exists(patch):
    print(open(patch).read().rstrip())
sys.exit(1 if wa else 0)
