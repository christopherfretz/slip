#!/usr/bin/env python3
"""Compile units of a compilation database before and after a namespace move and
compare their sections with compare_sections.py.

compare_units.py --db <compile_commands.json> --tree <source root in the database>
  --after <copy of that root with the patch applied> --from clang --to llvm
  --out <new folder> [--compiler g++-13] [--flags=-O2] [--drop=<regex>]
  [--had <symbols>] [--only <file with one path part per line>] [-j 8]

Each command is run as it stands, with the compiler replaced, `--flags` added
at its end, and `--tree` replaced by `--after` for the second side. What lies
outside `--tree` (a build folder with generated headers) is read by both.
"""
import argparse, concurrent.futures, json, os, re, shlex, subprocess, sys

ap = argparse.ArgumentParser()
for name in ("db", "tree", "after", "out"):
    ap.add_argument(f"--{name}", required=True)
ap.add_argument("--from", dest="old", required=True)
ap.add_argument("--to", dest="new", required=True)
ap.add_argument("--compiler", default="g++-13")
ap.add_argument("--flags", default="-O2")
ap.add_argument("--drop", help="arguments to leave out, a full match")
ap.add_argument("--had")
ap.add_argument("--only")
ap.add_argument("-j", type=int, default=8)
a = ap.parse_args()
tree, after = os.path.realpath(a.tree), os.path.realpath(a.after)
only = open(a.only).read().split() if a.only else None
os.makedirs(a.out)


def compile(job):
    n, side, unit = job
    root = tree if side == "before" else after
    args = unit.get("arguments") or shlex.split(unit["command"])
    out, skip = [a.compiler], False
    for x in args[1:]:
        if skip or x in ("-c", "-o", "-MF", "-MT", "-MQ"):
            skip = not skip and x != "-c"
        elif not (x in ("-MD", "-MMD", "-Werror") or a.drop and re.fullmatch(a.drop, x)):
            out.append(x)
    move = lambda x: re.sub(rf"{re.escape(tree)}(?=/|$)", lambda _: root, x)
    obj = os.path.realpath(f"{a.out}/{n:04}-{side}.o")
    out = [move(x) for x in out] + shlex.split(a.flags)
    out += ["-w", "-ffunction-sections", "-fdata-sections", f"-ffile-prefix-map={root}=/T", "-c", "-o", obj]
    p = subprocess.run(out, cwd=move(unit["directory"]), capture_output=True, text=True, errors="replace")
    if p.returncode:
        at = p.stderr.find("error:")
        return f"{unit['file']} {side}: DOES NOT COMPILE: {p.stderr[max(at, 0):][:300]}"


units = json.load(open(a.db))
if only is not None:
    units = [u for u in units if any(part in u["file"] for part in only)]
with open(f"{a.out}/units.txt", "w") as names:
    names.writelines(f"{n:04} {u['file']}\n" for n, u in enumerate(units))
with concurrent.futures.ThreadPoolExecutor(a.j) as pool:
    jobs = [(n, side, u) for n, u in enumerate(units) for side in ("before", "after")]
    failed = [f for f in pool.map(compile, jobs) if f]
print("\n".join(failed + [f"{len(units)} unit(s), {len(failed)} compile(s) failed"]), flush=True)
sides = [[f"{a.out}/{n:04}-{s}.o" for s in ("before", "after")] for n in range(len(units))]
pairs = [o for pair in sides if all(map(os.path.exists, pair)) for o in pair]
if not pairs:
    sys.exit("nothing to compare")
beside = os.path.join(os.path.dirname(os.path.abspath(__file__)), "compare_sections.py")
had = ["--had", a.had] if a.had else []
rc = subprocess.run([sys.executable, beside, "--from", a.old, "--to", a.new, *had, *pairs]).returncode
sys.exit(rc or bool(failed))
