"""Run the two-reader spelling trial, without writing into the source tree."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

src = Path(__file__).resolve().parent
out = Path(tempfile.mkdtemp(prefix="alias-conversion-"))
compiler = shutil.which(os.getenv("CXX", "clang++"))
db = []
for path in [src / "m.cpp", src / "c.cpp"]:
    db.append(dict(directory=str(src), file=str(path),
                   arguments=[compiler, "-std=c++20", "-c", str(path)]))
(out / "db.json").write_text(json.dumps(db))
subprocess.run([sys.argv[1], "migrate", "run", "--from", "legacy", "--to", "acme",
                "-j", "1", "--judge-rounds", "2", "--site-ladders",
                "--db", out / "db.json", "--owned", src, "--store", out / "store",
                "--summary", out / "summary.json", "--relative-to", src,
                "--patch", out / "final.patch", "--vfs", out / "vfs.json"],
               env=dict(os.environ, SLIP_HARNESS="1"), check=True, stdout=subprocess.DEVNULL)
summary = json.loads((out / "summary.json").read_text())
ladders = summary["rounds"][0]["site_ladders"]
print(out)
print(summary["stop_reason"], len(summary["sides"]["movers"]), "movers")
for step in ladders["blame"]:
    for row in step["refutations"]:
        evidence = row["evidence"]
        if evidence.get("kind") == "Changed":
            pre = evidence["pre"]
            print(step["verify_round"], pre["node"], pre["offset"], row["blame"], row["target"])
    print("trials", step["trial_elements"])
