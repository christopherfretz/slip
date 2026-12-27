#!/usr/bin/env python3
"""gate.py <slip> <case out dir>: read again what the publication gate read: `slip verify` of every overlay the run
stored, with every declared table it stored, from a fresh parse of the unchanged source (run.py's verify step, for
images the run withheld). Prints the tool's report and the per-observer reasons and findings."""
import json, pathlib, shutil, subprocess, sys
slip, root = sys.argv[1], pathlib.Path(sys.argv[2])
ms, st, src = root / "migrate-store", root / "gate-store", root / "src"
if st.exists(): shutil.rmtree(st)
p = subprocess.run([slip, "parse", "-j", "1", "--db", src / "compile_commands.json", "--store", st, "--owned", src, "--readonly", src / "dep"], capture_output=True, text=True)
plan = next(l[5:].strip() for l in p.stdout.splitlines() if l.startswith("plan "))
shutil.copytree(ms / "blobs", st / "blobs", dirs_exist_ok=True); shutil.copytree(ms / "overlays", st / "overlays", dirs_exist_ok=True)
n = 0
for ov in sorted((ms / "overlays").glob("*.ovly"), key=lambda p: p.stat().st_mtime):
    for dec in sorted((ms / "declared").glob("*.decl"), key=lambda p: p.stat().st_mtime):
        n += 1; rep = root / f"gate-{ov.stem[:8]}-{dec.stem[:8]}.json"
        p = subprocess.run([slip, "verify", "--round", str(n), "--findings", "1000", "-j", "1", "--plan", plan, "--overlay", ov.stem,
                            "--store", st, "--declared", dec, "--strict-patterns", "--report", rep], capture_output=True, text=True)
        print(f"-- overlay {ov.stem[:8]} declared {dec.stem[:8]}: exit {p.returncode}")
        for l in (p.stdout + p.stderr).splitlines():
            if not l.startswith(("run ", "report ", "wall", "peak", "closed", "plan ")) and not (l.startswith("observer ") and l.endswith(" 0")): print("   ", l[:300])
        if rep.exists():
            r = json.loads(rep.read_text())
            for k in ("acceptance", "findings", "observers", "not_verified", "stale", "ownership"):
                if k in r: print("   #", k, json.dumps(r[k])[:1800])
