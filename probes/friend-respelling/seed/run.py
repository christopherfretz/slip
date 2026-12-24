"""The seed of lib/IR, reduced: builds the images, runs the engine on `before`, and verify on `before` -> `hand`.
Also runs both with `qualified`: `before` with one line changed, the friend of Module written with its namespace.
usage: python3 run.py <slip binary> <new output directory>"""
import json, os, pathlib, shutil, subprocess, sys
SLIP, OUT = pathlib.Path(sys.argv[1]).resolve(), pathlib.Path(sys.argv[2]).resolve()
HERE = pathlib.Path(__file__).resolve().parent
OPEN = "namespace acme {\nstruct Dep {\n  int d;\n};\n} // namespace acme\n"
def sh(a, cwd): return subprocess.run([str(x) for x in a], cwd=cwd, capture_output=True, text=True, env=dict(os.environ, SLIP_HARNESS="1"))
def build(d):
    o = {}
    for cc in ("clang++-19", "g++-13", "g++-14"):
        for s in (17, 20, 23):
            c = sh([cc, f"-std=c++{s}", "-Idep", "-Iown", "own/main.cpp", "own/other.cpp", "-o", "x"], d)
            o[f"{cc} {s}"] = sh(["./x"], d).returncode if c.returncode == 0 else c.stderr[:200]
    (d / "x").unlink(missing_ok=True)
    return sorted(set(map(str, o.values())))
def image(d, name, opens):
    shutil.copytree(HERE / ("hand" if name == "hand" else "before"), d)
    if name == "qualified":
        h = d / "own/module.h"; t = h.read_text(); u = t.replace("friend class ListTraits<Function>;", "friend class legacy::ListTraits<legacy::Function>;"); assert t != u; h.write_text(u)
    if opens: (d / "dep/rng.h").write_text((d / "dep/rng.h").read_text() + OPEN)
def cdb(d, std):
    p = d.parent / f"cdb{std}.json"
    p.write_text(json.dumps([{"directory": str(d), "file": f, "command": f"clang++-19 -std=c++{std} -Idep -Iown -c {f}"} for f in ("own/main.cpp", "own/other.cpp")]))
    return p
MODES = {"ordinary": [], "ladders": ["--site-ladders", "--judge-rounds", "20"], "engine": ["--judged-control", "--judge-rounds", "40"]}
for NAME, opens in ((n, o) for n in ("before", "qualified") for o in (False, True)):
    r = OUT / (NAME + ("-opens" if opens else "-closed")); r.mkdir(parents=True)
    for n in (NAME, "hand"): image(r / n, n, opens); print(f"[{r.name}] {n}: exit value(s) of 9 builds {build(r / n)}")
    for std in (17, 20, 23):
        db = cdb(r / NAME, std)
        for m, x in MODES.items():
            t = r / f"{m}-{std}"; t.mkdir()
            e = sh([SLIP, "migrate", "run", "--closed-world", "--placement-assumptions", "--db", db, "--from", "legacy", "--to", "acme", "--owned", r / f"{NAME}/own", "--readonly", r / f"{NAME}/dep", "--store", t / "st", "-j", "1", "--patch", t / "patch", "--summary", t / "summary.json", "--relative-to", r / NAME, *x], t)
            (t / "log").write_text(e.stdout + e.stderr); shutil.rmtree(t / "st", ignore_errors=True)
            v = ""
            if (t / "patch").exists() and (t / "patch").stat().st_size:
                shutil.copytree(r / NAME, t / "post"); sh(["patch", "-p0", "-s", "-i", t / "patch"], t / "post"); v = f"after {build(t / 'post')}"
            try: q = json.loads((t / "summary.json").read_text()); c = q["stayer_census"]; v += f" stop {q['stop_reason']} movers {c['movers']} stayers {c['stayers']} {c['by_rule']} {[(x['name'], x['rule']) for x in c.get('rows', [])]}"
            except Exception as ex: v += " no summary: " + e.stderr[-300:]
            print(f"[{r.name}] C++{std} {m}: exit {e.returncode} {v}", flush=True)
        t = r / f"verify-{std}"; t.mkdir(); st = t / "st"; own = ["--owned", r / f"{NAME}/own", "--readonly", r / f"{NAME}/dep"]
        plan = next(l[5:].strip() for l in sh([SLIP, "parse", "-j", "1", "--db", db, "--store", st, *own], t).stdout.splitlines() if l.startswith("plan "))
        (t / "rule.txt").write_text("relocate legacy => :: acme\nstayer legacy::Rng\nstayer legacy::Module\n")
        roots = ["--root", r / NAME, "--post", r / "hand"]
        d = sh([SLIP, "declare", "-j", "1", "--plan", plan, "--from", t / "rule.txt", "--out", t / "declared", "--store", st, *own, *roots], t)
        sh([SLIP, "verify", "-j", "1", "--plan", plan, "--declared", t / "declared", *roots, "--store", st, "--report", t / "report.json"], t)
        q = json.loads((t / "report.json").read_text()) if (t / "report.json").exists() else {"verdict": d.stderr[-300:]}
        print(f"[{r.name}] C++{std} verify {NAME} -> hand: {q['verdict']}", [(g["kind"], g["name"], g.get("field")) for g in q.get("findings", {}).get("groups", [])], [e["name"] for s in q.get("agreement", {}).get("stale", []) for e in s.get("entities", [])], flush=True)
