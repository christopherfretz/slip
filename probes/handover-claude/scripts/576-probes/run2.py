#!/usr/bin/env python3
"""run.py <slip binary> <out dir> [case prefix...]: migrate run --from legacy --to acme over each case, then
compile + run the image with clang++-19 and `slip verify` it, as wp343_run_image (migrate_run.rs) does."""
import json, os, pathlib, re, shutil, subprocess, sys
here = pathlib.Path(__file__).parent
slip, out = sys.argv[1], pathlib.Path(sys.argv[2])
want = sys.argv[3:]
extra = os.environ.get("MIGRATE_OPTS", "").split()
def sh(args, harness=True):
    env = dict(os.environ); env.pop("SLIP_HARNESS", None); env.pop("SLIP_REQUAL_CENSUS", None)
    if harness: env["SLIP_HARNESS"] = "1"
    p = subprocess.run([str(a) for a in args], capture_output=True, text=True, env=env, errors="replace")
    return p.returncode, p.stdout, p.stderr
def one(case):
    root = out / case.name
    if root.exists(): shutil.rmtree(root)
    src = root / "src"; shutil.copytree(case, src); exp = int((src / "expect").read_text()); (src / "expect").unlink()
    a = src / "a.cpp"; tus = sorted(src.glob("*.cpp"))
    cdb = src / "compile_commands.json"
    cdb.write_text(json.dumps([{"directory": str(src), "file": str(t), "arguments": ["/usr/bin/clang++-19", "-std=c++20", f"-I{src}", "-c", str(t)]} for t in tus]))
    pre = subprocess.run(["clang++-19", "-std=c++20", "-fuse-ld=lld", *map(str, tus), "-o", str(root / "pre")], capture_output=True, text=True)
    before = "BEFORE-REJECTED " + "; ".join(l for l in pre.stderr.splitlines() if "error" in l)[:300] if pre.returncode else f"{subprocess.run([str(root / 'pre')]).returncode}"
    ms, vs = root / "migrate-store", root / "verify-store"
    f = {k: root / v for k, v in dict(patch="final.patch", vfs="vfs.json", declared="declared.decl", summary="summary.json").items()}
    code, o, e = sh([slip, "migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1", "--db", cdb, "--owned", src, "--readonly", src / "dep",
                     "--store", ms, "--patch", f["patch"], "--vfs", f["vfs"], "--declared", f["declared"], "--summary", f["summary"], "--relative-to", src, *extra, *(["--policy", src / "policy"] if (src / "policy").exists() else [])])
    (root / "migrate.log").write_text(f"exit {code}\n{o}\n--- stderr\n{e}")
    s = json.loads(f["summary"].read_text()) if f["summary"].exists() else {}
    print(f"== {case.name}: before={before} migrate exit {code} stop={s.get('stop_reason')} rounds={len(s.get('rounds', []))}")
    for u in s.get("frozen_observers", []): print(f"   withdrawn: {pathlib.Path(u['main_path']).name} round {u['first_failed_round']} cause {u['cause']}")
    for i, r in enumerate(s.get("rounds", []), 1):
        x = {k: v for k, v in (r.get("sites_by_reason") or {}).items() if v}
        print(f"   round {i}: sites={x} fold_error={r.get('fold_error')} {r.get('fold_error_detail') or ''}")
        g = r.get("publication")
        if g: print(f"     gate: set={r.get('edit_set_state')} edits={r.get('edits')} checked={g['checked']} rejected={len(g['rejected'])} unverified={g['unverified']} missing={len(g['missing'])} -> {r['stop_reason']}")
        p = ms / f"pins-explain.{i}"
        if p.exists():
            for l in p.read_text(errors="replace").splitlines():
                if l.startswith("pin\t"): print("     ", l.replace("\t", " | ")[:260])
    if code:
        for l in (o + e).splitlines()[-4:]: print("   |", l[:400])
        return
    patch = f["patch"].read_text() if f["patch"].exists() else ""
    for l in patch.splitlines():
        if l[:1] in "+-" and l[:3] not in ("+++", "---"): print("   ", l)
    if not patch: print("    (empty patch)")
    prog = root / "prog"
    c = subprocess.run(["clang++-19", "-std=c++20", "-fuse-ld=lld", *(["-ivfsoverlay", str(f["vfs"])] if f["vfs"].exists() else []), *map(str, tus), "-o", str(prog)], capture_output=True, text=True)
    img = "clang REJECTS: " + "; ".join(l for l in c.stderr.splitlines() if "error" in l)[:300] if c.returncode else f"runs={subprocess.run([str(prog)]).returncode} want={exp}"
    syms = {}
    for t in tus:
        ob = root / (t.stem + ".o")
        subprocess.run(["clang++-19", "-std=c++20", *(["-ivfsoverlay", str(f["vfs"])] if f["vfs"].exists() else []), "-c", str(t), "-o", str(ob)], capture_output=True)
        for l in subprocess.run(["nm", "-C", str(ob)], capture_output=True, text=True).stdout.splitlines():
            m = re.match(r"\S*\s+(\w) (?:.*? )?(legacy|acme)::(.*)", l)
            if m: syms.setdefault(m[3], {}).setdefault(m[2], set()).add(t.stem + ":" + m[1])
    for n, d in syms.items():
        if len(d) == 2: print("   BOTH-NAMESPACES symbol", n, {k: sorted(v) for k, v in d.items()})
    verdict = "no overlay"
    if s.get("overlay"):
        code, o, e = sh([slip, "parse", "-j", "1", "--db", cdb, "--store", vs, "--owned", src, "--readonly", src / "dep"], False)
        plan = next((l[5:].strip() for l in o.splitlines() if l.startswith("plan ")), None)
        for sub in ("blobs",):
            shutil.copytree(ms / sub, vs / sub, dirs_exist_ok=True)
        for p in ms.rglob(s["overlay"] + ".*"):
            d = vs / p.relative_to(ms); d.parent.mkdir(parents=True, exist_ok=True); shutil.copy2(p, d)
        ids = [u["observer"] for u in s["units"]]
        if not plan or not ids: verdict = f"plan={plan} edited={len(ids)}"
        else:
            sel = root / "sel"; sel.write_text("\n".join(ids)); rep = root / "report.json"
            code, o, e = sh([slip, "verify", "--round", "1", "--findings", "1000", "-j", "1", "--plan", plan, "--overlay", s["overlay"], "--store", vs,
                             "--declared", f["declared"], "--harness-selection", sel, "--report", rep])
            verdict = f"verify exit {code} " + (json.loads(rep.read_text()).get("verdict") if rep.exists() else (o + e)[-300:])
            if "verified" not in verdict or "not_verified" in verdict:
                verdict += "\n" + "\n".join("      " + l[:240] for l in (o + e).splitlines()[:12])
    print(f"   image: {img}; {verdict}")
for case in sorted(pathlib.Path(os.environ.get("CASES", here / "cases")).iterdir()):
    if not want or any(case.name == w[1:] if w[0] == '=' else case.name.startswith(w) for w in want):
        try: one(case)
        except Exception as x: print(f"== {case.name}: RUNNER {x!r}")
