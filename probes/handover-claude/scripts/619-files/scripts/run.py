#!/usr/bin/env python3
"""Verify each top-level C++ header of one GCC against itself, and list the causes.

One unit per header: `#include <header>` and one small function. The unit is
parsed and then compared with a copy of itself, so every finding is something
that Slip cannot decide in the header and no difference.

  run.py --slip SLIP (--gcc-prefix PREFIX | --gcc-install-dir INSTALL) --gxx G++
         --work DIR [--flags=FLAGS] [-j N] [--findings N] [HEADER...]

PREFIX and INSTALL are what clang's --gcc-toolchain and --gcc-install-dir take.
G++ is the same GCC and also compiles each unit. FLAGS name the standard; they
are `-std=c++26 -freflection` if they are not given. DIR is emptied of
the units that are run. The table goes to standard output. The row `(none)` is
the same unit without an include. The causes are those of the findings that verify
lists, so a small --findings hides some. Standard error gets the counts, taken
from the rows of the table.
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
ap.add_argument("--cc", default="clang++-19")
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
    main.write_text(("" if header == NONE else f"#include <{header}>\n") + BODY)
    shutil.copytree(root / "src", root / "same")
    line = [a.cc, SELECT, *FLAGS, "-w", "-c", str(main)]
    entry = {"directory": str(root / "src"), "file": str(main), "arguments": line}
    (root / "cdb.json").write_text(json.dumps([entry]))
    accepted = run([a.gxx, *FLAGS, "-w", "-fsyntax-only", str(main)], root).returncode == 0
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
    nv = report.get("not_verified") or []
    by = {q["observer"] for q in report.get("verified_by_outcome") or []}
    tier = "strict" if report["verdict"] == "verified" else "outcome" if nv and all(q["observer"] in by for q in nv) else "refused"
    left = sorted({f"{z.get('rule')} {str(z.get('cause')).split(' ')[-1]} {z.get('kind')}={z.get('keys')}" for q in nv for z in q.get("not_waived") or []})
    if os.environ.get("ZZ_SPLIT"):
        pathlib.Path(a.work, re.sub(r"\W", "_", header) + ".split").write_text("".join(sorted(set(l + "\n" for l in parsed.stderr.splitlines() + compared.stderr.splitlines() if l.startswith("ZZSPLIT")))))
    shutil.rmtree(root, ignore_errors=True)
    return [*row, tier, "; ".join(left), "; ".join(causes)]


with ThreadPoolExecutor(a.j) as pool:
    rows = list(pool.map(one, a.headers or names()))
print("header", "g++", "verdict", "causes", sep="\t")
for row in rows:
    print(*row, sep="\t")


def count(title, items):
    print(title, file=sys.stderr)
    for item, n in sorted(collections.Counter(items).items(), key=lambda x: (-x[1], x[0])):
        print(f"  {n:3} {item}", file=sys.stderr)


print(collections.Counter(r[2] for r in rows if r[0] != NONE), file=sys.stderr)
