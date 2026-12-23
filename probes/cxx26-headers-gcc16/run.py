#!/usr/bin/env python3
"""Verify each top-level C++ header of one GCC against itself, and list the causes.

One unit per header: `#include <header>` and one small function. The unit is
parsed and then compared with a copy of itself, so every finding is something
that Slip cannot decide in the header and no difference.

  run.py --slip SLIP --gcc-prefix PREFIX --work DIR [--gxx G++] [-j N]
         [--findings N] [HEADER...]

PREFIX is the installation of the GCC (what --gcc-toolchain takes). G++ also
compiles each unit; it is PREFIX/bin/g++ if it is not given. DIR is emptied of
the units that are run. The table goes to standard output. The row `(none)` is
the same unit without an include. The causes are those of the findings that verify
lists, so a small --findings hides some.
"""
import argparse
import collections
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

FLAGS = ["-std=c++26", "-freflection"]
BODY = """namespace llvm::sys { inline int other() { return 7; } }
int main() { return llvm::sys::other(); }
"""
NONE = "(none)"

ap = argparse.ArgumentParser()
ap.add_argument("--slip", required=True, type=os.path.abspath)
ap.add_argument("--gcc-prefix", required=True, type=os.path.abspath)
ap.add_argument("--work", required=True, type=os.path.abspath)
ap.add_argument("--gxx")
ap.add_argument("-j", type=int, default=2)
ap.add_argument("--findings", type=int, default=1_000_000, help="limit of the findings listed")
ap.add_argument("headers", nargs="*")
a = ap.parse_args()
gxx = a.gxx or f"{a.gcc_prefix}/bin/g++"
env = {k: v for k, v in os.environ.items() if not k.startswith("KILN_")}


def run(command, cwd):
    return subprocess.run(command, cwd=cwd, env=env, capture_output=True, text=True)


def names():
    found = [d for d in pathlib.Path(a.gcc_prefix, "include/c++").iterdir() if d.is_dir()]
    if len(found) != 1:
        sys.exit(f"not one version below {a.gcc_prefix}/include/c++")
    files = (p.name for p in found[0].iterdir() if p.is_file())
    return [NONE, *sorted(n for n in files if "." not in n or n.endswith(".h"))]


def message(text):
    """The first error of a parse, with the path cut to its last part."""
    line = next((l for l in text.splitlines() if re.search(r":\d+:\d+: ", l)), text.strip()[-200:])
    return re.sub(r"^.*/([^/ ]+:\d+:\d+: )", r"\1", line)


def one(header):
    root = pathlib.Path(a.work, re.sub(r"\W", "_", header))
    shutil.rmtree(root, ignore_errors=True)
    (root / "src").mkdir(parents=True)
    main = root / "src/m.cpp"
    main.write_text(("" if header == NONE else f"#include <{header}>\n") + BODY)
    shutil.copytree(root / "src", root / "same")
    line = ["clang++-19", f"--gcc-toolchain={a.gcc_prefix}", *FLAGS, "-w", "-c", str(main)]
    entry = {"directory": str(root / "src"), "file": str(main), "arguments": line}
    (root / "cdb.json").write_text(json.dumps([entry]))
    accepted = run([gxx, *FLAGS, "-w", "-fsyntax-only", str(main)], root).returncode == 0
    row = [header, "accepts" if accepted else "refuses"]
    parsed = run([a.slip, "parse", "-j", "1", "--db", "cdb.json", "--store", "store"], root)
    if parsed.returncode:
        return [*row, "rejected", message(parsed.stderr)]
    plan = re.search(r"^plan (\S+)", parsed.stdout, re.M)[1]
    compared = run(
        [a.slip, "verify", "-j", "1", "--findings", str(a.findings),
         "--plan", plan, "--store", "store", "--root", "src", "--post", "same",
         "--report", "report.json"], root)
    try:
        report = json.loads((root / "report.json").read_text())
    except OSError:
        return [*row, "no report", message(compared.stderr)]
    causes = sorted({g.get("cause") or g["kind"] for g in report["findings"]["groups"]})
    return [*row, report["verdict"], "; ".join(causes)]


with ThreadPoolExecutor(a.j) as pool:
    rows = list(pool.map(one, a.headers or names()))
print("header", "g++", "verdict", "causes", sep="\t")
for row in rows:
    print(*row, sep="\t")
for (verdict, causes), n in collections.Counter((r[2], r[3]) for r in rows).most_common():
    print(n, verdict, causes, sep="\t", file=sys.stderr)
