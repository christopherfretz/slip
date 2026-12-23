#!/usr/bin/env python3
"""Verify each top-level C++ header of one GCC against itself, and list the causes.

One unit per header: `#include <header>` and one small function. The unit is
parsed and then compared with a copy of itself, so every finding is something
that Slip cannot decide in the header and no difference.

  run.py --slip SLIP (--gcc-prefix PREFIX | --gcc-install-dir INSTALL) --gxx G++
         --work DIR [--flags=FLAGS] [--compiler NAME] [-j N] [--findings N]
         [HEADER | PROGRAM.cpp]...

PREFIX and INSTALL are what clang's --gcc-toolchain and --gcc-install-dir take.
G++ is the same GCC and also compiles each unit. FLAGS name the standard; they
are `-std=c++26 -freflection` if they are not given. NAME is the compiler that the
compile command names, which sets the front end's clang level: `clang++-19` (the
default) is level 19, a g++ is level 22. DIR is emptied of the units that are run.
An argument that ends in .cpp is a program and is run as it is.

The table goes to standard output. The row `(none)` is the unit without an include.
Its columns:

  slip      strict: no finding. by outcome: findings, all of them waived.
            refused: at least one not waived. rejected: the front end has an error.
  causes    of all findings that verify lists, so a small --findings hides some
  blocking  what verify names as not waived; for a rejected unit, the error

Strict and by outcome are both accepted. Standard error gets the counts, taken from
the rows of the table.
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

BODY = """namespace llvm::sys { inline int other() { return 7; } }
int main() { return llvm::sys::other(); }
"""
NONE = "(none)"

ap = argparse.ArgumentParser()
ap.add_argument("--slip", required=True, type=os.path.abspath)
where = ap.add_mutually_exclusive_group(required=True)
where.add_argument("--gcc-prefix", type=os.path.abspath)
where.add_argument("--gcc-install-dir", type=os.path.abspath)
ap.add_argument("--gxx", required=True)
ap.add_argument("--work", required=True, type=os.path.abspath)
ap.add_argument("--flags", default="-std=c++26 -freflection")
ap.add_argument("--compiler", default="clang++-19")
ap.add_argument("-j", type=int, default=2)
ap.add_argument("--findings", type=int, default=1_000_000, help="limit of the findings listed")
ap.add_argument("headers", nargs="*")
a = ap.parse_args()
FLAGS = a.flags.split()
if a.gcc_prefix:
    SELECT = f"--gcc-toolchain={a.gcc_prefix}"
    versions = [d for d in pathlib.Path(a.gcc_prefix, "include/c++").iterdir() if d.is_dir()]
    if len(versions) != 1:
        sys.exit(f"not one version below {a.gcc_prefix}/include/c++")
    HEADERS = versions[0]
else:
    SELECT = f"--gcc-install-dir={a.gcc_install_dir}"
    install = pathlib.Path(a.gcc_install_dir)
    HEADERS = install.parents[3] / "include/c++" / install.name
env = {k: v for k, v in os.environ.items() if not k.startswith("KILN_")}


def run(command, cwd):
    return subprocess.run(command, cwd=cwd, env=env, capture_output=True, text=True)


def names():
    files = (p.name for p in HEADERS.iterdir() if p.is_file())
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
    if header.endswith(".cpp"):
        shutil.copy(header, main)
        header = pathlib.Path(header).name
    else:
        main.write_text(("" if header == NONE else f"#include <{header}>\n") + BODY)
    shutil.copytree(root / "src", root / "same")
    line = [a.compiler, SELECT, *FLAGS, "-w", "-c", str(main)]
    entry = {"directory": str(root / "src"), "file": str(main), "arguments": line}
    (root / "cdb.json").write_text(json.dumps([entry]))
    accepted = run([a.gxx, *FLAGS, "-w", "-fsyntax-only", str(main)], root).returncode == 0
    row = [header, "accepts" if accepted else "refuses"]
    parsed = run([a.slip, "parse", "-j", "1", "--db", "cdb.json", "--store", "store"], root)
    if parsed.returncode:
        return [*row, "rejected", "", message(parsed.stderr)]
    plan = re.search(r"^plan (\S+)", parsed.stdout, re.M)[1]
    compared = run(
        [a.slip, "verify", "-j", "1", "--findings", str(a.findings),
         "--plan", plan, "--store", "store", "--root", "src", "--post", "same",
         "--report", "report.json"], root)
    try:
        report = json.loads((root / "report.json").read_text())
    except OSError:
        return [*row, "no report", "", message(compared.stderr)]
    causes = sorted({g.get("cause") or g["kind"] for g in report["findings"]["groups"]})
    blocking = sorted({n["cause"] for n in report.get("not_waived", [])})
    if report["verdict"] == "verified":
        slip = "strict"
    elif report["observers"]["verified_by_outcome"]:
        slip = "by outcome"
    else:
        slip = "refused"
    return [*row, slip, "; ".join(causes), "; ".join(blocking)]


with ThreadPoolExecutor(a.j) as pool:
    rows = list(pool.map(one, a.headers or names()))
print("header", "g++", "slip", "causes", "blocking", sep="\t")
for row in rows:
    print(*row, sep="\t")


def count(title, items):
    print(title, file=sys.stderr)
    for item, n in sorted(collections.Counter(items).items(), key=lambda x: (-x[1], x[0])):
        print(f"  {n:3} {item}", file=sys.stderr)


rows = [r for r in rows if r[0] != NONE]
refused = [r[4].split("; ") for r in rows if r[2] == "refused"]
count("g++:", (r[1] for r in rows))
count("slip:", (r[2] for r in rows))
print(f"  {sum(r[2] in ('strict', 'by outcome') for r in rows):3} accepted", file=sys.stderr)
count("refused with the blocking cause:", (c for causes in refused for c in causes))
count("refused with no other blocking cause:", (c[0] for c in refused if len(c) == 1))
count("refused with exactly these blocking causes:", ("; ".join(c) for c in refused))
