"""Run with python3 run.py /path/to/slip /empty/output/path [--queue]."""
import argparse
import json
import os
from pathlib import Path
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("slip", type=Path)
parser.add_argument("output", type=Path)
parser.add_argument("--queue", action="store_true")
parser.add_argument("--reverse", action="store_true")
parser.add_argument("--member", action="store_true")
parser.add_argument("--braces", action="store_true")
args = parser.parse_args()
root = args.output.resolve()
src = root / "src"
src.mkdir(parents=True)
opening = "namespace old::N { inline int y(){return 2;} }"
if args.braces:
    opening = "namespace old { namespace N { inline int y(){return 2;} } }"
files = {
    "stays.h": "namespace old::N { inline int x(){return 1;} }\n",
    "moves.h": opening + "\nnamespace old { struct A{}; struct B{}; struct C{}; }\n",
    "m.cpp": '#include "stays.h"\n#include "moves.h"\nusing namespace old;\n#include "body.inc"\n',
    "body.inc": "int k=N::x();\nA a; B b; C c;\n",
}
if args.member:
    files["body.inc"] = "int k=N::x(); int j=N::y();\n"
else:
    files["body.inc"] += "".join(f"A a{i}; B b{i}; C c{i};\n" for i in range(38))
rebuilt = ["body.inc", "stays.h"]
if args.queue:
    files["moves.h"] += "namespace old { struct D{}; struct E{}; struct F{}; }\n"
    files["body.inc"] += "".join(f"old::{n} q{n}{i};\n" for n in "DEF" for i in range(2))
    for i in range(2):
        files[f"def{i}.h"] = f"""struct Base{i} {{}}; struct Child{i} : Base{i} {{}};
#ifdef THIRD
namespace acme {{ constexpr int Name{i}(Child{i}){{return 2;}} }}
#endif
namespace old {{ inline int Name{i}(int){{return 1;}} }}
"""
        files[f"extra{i}.cpp"] = f'#include "def{i}.h"\n#include "other{i}.inc"\n'
        files[f"other{i}.inc"] = f"int value{i}=old::Name{i}(42);\n"
        rebuilt.append(f"other{i}.inc")
        files[f"third{i}.cpp"] = f"""#define THIRD
#include "def{i}.h"
#include "stays.h"
using namespace old;
constexpr int Name{i}(Base{i}){{return 1;}}
constexpr int v{i}=Name{i}(Child{i}{{}});
static_assert(v{i}==1);
"""
commands = []
for name, text in files.items():
    path = src / name
    path.write_text(text)
    if name.endswith(".cpp"):
        commands.append(dict(directory=str(src), file=str(path),
                             arguments=["clang++", "-std=c++20", "-c", str(path)]))
if args.reverse:
    commands.reverse()
db = root / "compile_commands.json"
db.write_text(json.dumps(commands))
cmd = [args.slip.resolve(), "migrate", "run", "--from", "old", "--to", "acme",
       "-j", "1", "--judge-rounds", "40", "--db", db, "--owned", src]
for name in rebuilt:
    cmd.extend(["--rebuilt", src / name])
cmd.extend(["--store", root / "store", "--summary", root / "summary.json",
            "--relative-to", src, "--patch", root / "final.patch", "--vfs", root / "vfs.json",
            "--rounds-dir", root / "rounds", "--site-ladders"])
with (root / "log").open("w") as log:
    subprocess.run(cmd, env={**os.environ, "SLIP_HARNESS": "1"}, stdout=log,
                   stderr=subprocess.STDOUT, check=True)
summary = json.loads((root / "summary.json").read_text())
print(summary["stop_reason"], "pins", summary["pins_added"], "aliases", summary["alias_count"])
for turn in summary["rounds"]:
    for step, row in enumerate(turn["site_ladders"]["blame"], 1):
        print(step, (row["isolation"] or {}).get("stage", "-"),
              [e["element"] for e in row["trial_elements"]], len(row["refutations"]))
