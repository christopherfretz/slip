#!/usr/bin/env python3
"""Run the programs of this folder.

    run.py images  --slip <binary> [--std c++17,c++20,c++23] [name part ...]
    run.py migrate --slip <binary> [--std c++17,c++20,c++23] [name part ...]

`images`: compile before/ and after/ with both compilers, print the values, and
let `slip verify` compare the two images. `migrate`: `slip migrate run` on
before/ (`llvm` to `mason`), then the value of what it publishes and
`slip verify` on it.

GTEST_INCLUDE: the include directory of the LLVM tree's googletest
(third-party/unittest/googletest/include); only the `printer` programs need it.
"""
import argparse, json, os, pathlib, re, shutil, subprocess, tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).resolve().parent
CLANG = os.environ.get("CLANG", "clang++-19")
GCC = os.environ.get("GCC", "g++-14")


def sh(cmd, cwd):
    env = {**os.environ, "SLIP_HARNESS": "1"}
    return subprocess.run([str(c) for c in cmd], cwd=cwd, env=env, capture_output=True,
                          text=True, errors="replace")


def value(cc, std, units, inc, cwd, extra=()):
    exe = cwd / "x"
    c = sh([cc, "-w", "-std=" + std, *extra, *["-I" + str(i) for i in inc], *units, "-o", exe], cwd)
    return sh([exe], cwd).returncode if c.returncode == 0 else "does not build"


def rows(report, all_rows):
    kinds = {}
    for g in report["findings"]["groups"]:
        kinds[g["kind"]] = kinds.get(g["kind"], 0) + 1
        if all_rows or g["kind"] in ("derived_changed", "changed", "indeterminate"):
            pre, post = ((g.get(k) or "null")[:8] for k in ("pre", "post"))
            yield (f"    {g['kind']} {g.get('field')} {g.get('reason')} {pre} {post} "
                   f"| {' '.join(g['name'].split())[:150]}")
    yield f"    groups {kinds}"


def outcome(r, a):
    how = " (accepted by outcome)" if r.get("observers", {}).get("verified_by_outcome") else ""
    return [f"    verify: {r['verdict']}{how}", *rows(r, a.rows)]


def prepare(name, work):
    """Copy the program; the `printer` programs also get googletest's headers."""
    shutil.copytree(HERE / name, work, dirs_exist_ok=True)
    (work / "readonly").mkdir(exist_ok=True)
    if "printer" not in name:
        return True
    gtest = os.environ.get("GTEST_INCLUDE")
    if not gtest:
        return False
    for side in ("before", "after"):
        shutil.copytree(gtest, work / side, dirs_exist_ok=True)
    for f in (work / "after/gtest").rglob("*.h"):
        t = f.read_text()
        n = re.sub(r"\bllvm::(?!sys_)", "mason::", t).replace("namespace llvm {", "namespace mason {")
        if n != t:
            f.write_text(n)
    return True


def database(work, std):
    before, ro = work / "before", work / "readonly"
    units = sorted(before.glob("*.cpp"))
    (work / "cdb.json").write_text(json.dumps([
        {"directory": str(before), "file": str(u),
         "arguments": [CLANG, "-std=" + std, "-I" + str(before), "-I" + str(ro), "-c", str(u)]}
        for u in units]))
    return units, ro


def images(name, std, a, work):
    units, ro = database(work, std)
    vals = [[value(cc, std, [work / side / u.name for u in units], [work / side, ro], work)
             for cc in (CLANG, GCC)] for side in ("before", "after")]
    (work / "rule").write_text("relocate llvm => :: mason\n")
    own = ["--store", "store", "--owned", work / "before", "--readonly", ro]
    p = sh([a.slip, "parse", "-j", "1", "--db", "cdb.json", *own], work)
    plan = next((l[5:].strip() for l in p.stdout.splitlines() if l.startswith("plan ")), "?")
    sh([a.slip, "declare", "-j", "1", "--plan", plan, "--from", "rule", "--out", "map", *own,
        "--root", "before", "--post", "after"], work)
    v = sh([a.slip, "verify", "-j", "1", "--findings", "1000", "--plan", plan, "--declared", "map",
            "--root", "before", "--post", "after", "--store", "store", "--report", "r.json"], work)
    head = f"{name} {std} before {vals[0]} after {vals[1]}"
    if not (work / "r.json").exists():
        return f"{head} no report: {(p.stderr + v.stderr)[-300:]}"
    r = json.loads((work / "r.json").read_text())
    return "\n".join([head, *outcome(r, a)])


def migrate(name, std, a, work):
    units, ro = database(work, std)
    inc = [work / "before", ro]
    pol = ["--policy", work / "policy.txt"] if (work / "policy.txt").exists() else []
    was = value(CLANG, std, units, inc, work)
    sh([a.slip, "migrate", "run", "--from", "llvm", "--to", "mason", "-j", "1", *a.opt.split(),
        *pol, "--db", "cdb.json", "--owned", "before", "--readonly", ro, "--store", "store",
        "--summary", "s.json", "--relative-to", "before", "--patch", "p", "--vfs", "v.json",
        "--declared", "map"], work)
    if not (work / "s.json").exists():
        return f"{name} {std} before {was} no summary"
    s = json.loads((work / "s.json").read_text())
    patch = (work / "p").read_text() if (work / "p").exists() else ""
    now = value(CLANG, std, units, inc, work, ["-ivfsoverlay", work / "v.json"]) if patch else "-"
    line = (f"{name} {std} before {was} after {now} "
            f"{'published' if patch else 'nothing published'} {s['stop_reason']}")
    if not patch:
        return line
    # `slip verify` on what was published, in a store of its own.
    p = sh([a.slip, "parse", "-j", "1", "--db", "cdb.json", "--store", "own", "--owned", "before",
            "--readonly", ro], work)
    plan = next((x[5:].strip() for x in p.stdout.splitlines() if x.startswith("plan ")), "?")
    shutil.copytree(work / "store/blobs", work / "own/blobs", dirs_exist_ok=True)
    for f in list((work / "store").rglob(s["overlay"] + ".*")):
        to = work / "own" / f.relative_to(work / "store")
        to.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(f, to)
    (work / "selection").write_text("\n".join(u["observer"] for u in s["units"]))
    v = sh([a.slip, "verify", "--round", "1", "-j", "1", "--findings", "1000", "--plan", plan,
            "--overlay", s["overlay"], "--declared", "map", "--store", "own",
            "--harness-selection", "selection", "--report", "r.json"], work)
    if not (work / "r.json").exists():
        return f"{line} no report: {(v.stdout + v.stderr)[-300:]}"
    return "\n".join([line, *outcome(json.loads((work / "r.json").read_text()), a)])


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    p.add_argument("mode", choices=("images", "migrate"))
    p.add_argument("names", nargs="*")
    p.add_argument("--slip", required=True)
    p.add_argument("--std", default="c++17,c++20,c++23")
    p.add_argument("--rows", action="store_true", help="print every row, not only the changed ones")
    p.add_argument("--opt", default="", help="further options of `slip migrate run`")
    a = p.parse_args()
    a.slip = str(pathlib.Path(a.slip).resolve())
    names = sorted(str(d.parent.relative_to(HERE)) for d in HERE.rglob("before")
                   if a.mode == "migrate" or (d.parent / "after").exists())
    jobs = [(n, s) for n in names if not a.names or any(x in n for x in a.names)
            for s in a.std.split(",")]

    def one(job):
        name, std = job
        with tempfile.TemporaryDirectory(prefix="attempt-") as t:
            work = pathlib.Path(t)
            if not prepare(name, work):
                return f"{name} {std} skipped: GTEST_INCLUDE is not set"
            return (images if a.mode == "images" else migrate)(name, std, a, work)

    with ThreadPoolExecutor(5) as ex:
        for line in ex.map(one, jobs):
            print(line, flush=True)


if __name__ == "__main__":
    main()
