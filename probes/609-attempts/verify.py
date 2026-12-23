"""verify.py <slip> <standard> <file>...: the rows verify gives a file when nothing in it changes"""
import json
import pathlib
import shutil
import subprocess
import sys
import tempfile

slip, standard, *files = sys.argv[1:]
for f in files:
    with tempfile.TemporaryDirectory() as t:
        w = pathlib.Path(t)
        for tree in ("pre", "post"):
            (w / tree).mkdir()
            shutil.copy(f, w / tree / "m.cpp")
        unit = str(w / "pre/m.cpp")
        command = ["clang++-19", f"-std={standard}", "-c", unit]
        (w / "db.json").write_text(json.dumps([{"directory": str(w), "file": unit, "arguments": command}]))
        run = lambda *a: subprocess.run([slip, *map(str, a)], capture_output=True, text=True).stdout
        store = ["--store", w / "store"]
        parsed = run("parse", "-j1", "--db", w / "db.json", "--owned", w / "pre", *store)
        plan = next(l.split()[1] for l in parsed.splitlines() if l.startswith("plan "))
        report = w / "report.json"
        run("verify", "-j1", "--plan", plan, "--root", w / "pre", "--post", w / "post", *store, "--report", report)
        r = json.loads(report.read_text())
        print(pathlib.Path(f).name, standard, r["verdict"])
        for g in r["findings"]["groups"]:
            print("   ", g["kind"], "|", g.get("name"), "|", g.get("cause"))
