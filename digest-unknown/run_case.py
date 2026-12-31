#!/usr/bin/env python3
"""Runs `slip migrate run` in its one pass over programs of this directory.

    SLIP=<the built slip> python3 run_case.py <case>... --work <empty directory>

A case is a directory with its sources in `src/`, and beside it, where they are
needed, `std` (the standard, default c++20), `policy` (the lines of --policy),
`units` (the main files, default every .cpp and .cppm), `owned` (the files the run
owns, default all), `options` (more options), `xcxx` (`-x c++` in the database),
`apart` (every unit is a program of its own) and
`image-from` (see `borrow`).
`src/dep` is what the run does not own. The namespace `legacy` moves to `acme`.
Written to <work>/<case>: the tree, the run's files, and `said.txt`.
"""
import argparse
import concurrent.futures
import json
import os
import pathlib
import shutil
import subprocess
import sys

CLANG = os.environ.get("CLANGXX", "clang++-19")
GCC = os.environ.get("GXX", "g++-14")


def text(path, default=""):
    return path.read_text() if path.exists() else default


def value(compiler, std, src, units, program, apart=False):
    """The exit code of the program, or why there is none. With `apart` every
    unit is a program: all their values."""
    if apart:
        return " ".join(f"{u}:{value(compiler, std, src, [u], program)}" for u in units)
    cmd = [compiler, f"-std={std}", f"-I{src}", *[str(src / u) for u in units], "-o", program]
    made = subprocess.run(cmd, capture_output=True, text=True)
    if made.returncode:
        errors = [l for l in made.stderr.splitlines() if "error" in l or "undefined" in l]
        return "no program: " + (errors[0].replace(str(src), "src") if errors else "?")
    return subprocess.run([program], timeout=20).returncode


def run(case, work):
    root = work / case.name
    root.mkdir(parents=True)
    src = root / "src"
    shutil.copytree(case / "src", src)
    (src / "dep").mkdir(exist_ok=True)
    std = text(case / "std", "c++20").strip()
    units = text(case / "units").split() or sorted(p.name for p in src.glob("*.cpp")) + sorted(p.name for p in src.glob("*.cppm"))
    apart = (case / "apart").exists()
    linked = [u for u in units if u.endswith(".cpp")]
    language = ["-x", "c++"] if (case / "xcxx").exists() else []
    owned = [src / f for f in text(case / "owned").split()] or [src]
    compiler = shutil.which(CLANG)
    entries = [
        {"directory": str(src), "file": str(src / u),
         "arguments": [compiler, *language, f"-std={std}", f"-I{src}", "-c", str(src / u)]}
        for u in units
    ]
    (src / "compile_commands.json").write_text(json.dumps(entries, indent=1))
    (root / "policy").write_text(text(case / "policy"))
    args = ["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1",
            "--db", src / "compile_commands.json", *[a for o in owned for a in ("--owned", o)], "--readonly", src / "dep",
            "--store", root / "store", "--patch", root / "final.patch", "--vfs", root / "vfs.json",
            "--declared", root / "declared.decl", "--summary", root / "summary.json",
            "--relative-to", src, "--rounds-dir", root / "rounds", "--policy", root / "policy",
            *text(case / "options").split(),
            "--judged-control", "--closed-world", "--outcome-digest", "only"]
    env = dict(os.environ, SLIP_HARNESS="1")
    ran = subprocess.run([os.environ["SLIP"], *map(str, args)], capture_output=True, text=True, env=env)
    said = (ran.stdout + "\n" + ran.stderr).replace(str(root), "<work>")
    (root / "said.txt").write_text(said)
    out = {"case": case.name, "exit": ran.returncode}
    if (root / "summary.json").exists():
        summary = json.loads((root / "summary.json").read_text())
        out["stop"] = summary.get("stop_reason")
        out["unknown"] = find(summary, "digest_unknown_reasons")
        out["refusals"] = find(summary, "map_refusals")
    if (root / "rounds/conflicts.json").exists():
        items = json.loads((root / "rounds/conflicts.json").read_text())["items"]
        out["causes"] = [
            i["kind"] + (f' {pathlib.Path(i["place"]["file"]).name}:{i["place"]["line"]}' if i.get("place") else "")
            for i in items
        ]
    for name, cc in (("clang", CLANG), ("gcc", GCC)):
        out[f"before_{name}"] = value(cc, std, src, linked, str(root / f"before-{name}"), apart)
    out["published"] = (root / "final.patch").exists()
    out["images"] = image(root, src, root / "after")
    judge(case, root, out)
    (root / "end.json").write_text(json.dumps(out, indent=1))
    return out


def judge(case, root, out):
    """Compiles and runs the image in <root>/after, if there is one."""
    src, after = root / "src", root / "after"
    if not after.exists():
        return
    std = text(case / "std", "c++20").strip()
    units = text(case / "units").split() or sorted(p.name for p in src.glob("*.cpp"))
    diff = subprocess.run(["diff", "-ru", "-x", "compile_commands.json", "src", "after"], cwd=root, capture_output=True, text=True)
    lines = [l for l in diff.stdout.splitlines() if not l.startswith("diff ")]
    lines = [l.split("\t")[0] if l.startswith(("---", "+++")) else l for l in lines]
    (root / "image.diff").write_text("\n".join(lines) + "\n")
    for name, cc in (("clang", CLANG), ("gcc", GCC)):
        out[f"after_{name}"] = value(cc, std, after, units, str(root / f"after-{name}"), (case / "apart").exists())


def borrow(case, work, out):
    """The image of a run that stops before it makes one: `image-from` names another
    case and the files that are taken from the image of its run."""
    wanted = text(case / "image-from").split()
    root = work / case.name
    if out["images"] or not wanted or not (work / wanted[0] / "after").exists():
        return
    shutil.copytree(root / "src", root / "after")
    for f in wanted[1:]:
        shutil.copy(work / wanted[0] / "after" / f, root / "after" / f)
    out["image_from"] = wanted[0]
    judge(case, root, out)
    (root / "end.json").write_text(json.dumps(out, indent=1))


def image(root, src, after):
    """Writes the newest candidate overlay of the store over a copy of the sources:
    the number of the candidates."""
    overlays = sorted((root / "store/overlays").glob("*"), key=lambda p: p.stat().st_mtime_ns)
    if not overlays:
        return 0
    said = subprocess.run([os.environ["SLIP"], "dump", overlays[-1]], capture_output=True, text=True)
    shutil.copytree(src, after)
    for f in json.loads(said.stdout)["sections"]["overlay"]["files"]:
        blob = root / "store/blobs" / f["post"]["content"]
        (after / pathlib.Path(f["path"]).relative_to(src)).write_bytes(blob.read_bytes())
    return len(overlays)


def keep(case, work, out):
    """Copies what the run said beside the program, with <work> for the directory."""
    root, to = work / case.name, case / "run"
    if to.exists():
        shutil.rmtree(to)
    to.mkdir()
    clean = lambda t: t.replace(str(root), "<work>")
    (to / "end.json").write_text(clean(json.dumps(out, indent=1)) + "\n")
    if not case.name.endswith(("in-the-test", "minimal", "c++20", "c++23")):
        return
    summary = json.loads((root / "summary.json").read_text())
    names = ["plan_state", "stop_reason", "digest_table", "digest_unknown_reasons", "map_refusals",
             "records_accept_digest_unknown", "digest_rows_not_live_unequal", "changed_files"]
    lines = {n: find(summary, n) for n in names}
    (to / "summary-lines.json").write_text(clean(json.dumps(lines, indent=1)) + "\n")
    for name in ("conflicts.txt", "conflicts.json", "run.log"):
        if (root / "rounds" / name).exists():
            (to / name).write_text(clean((root / "rounds" / name).read_text()))
    (to / "said.txt").write_text((root / "said.txt").read_text())
    if (root / "image.diff").exists():
        shutil.copy(root / "image.diff", to / "image.diff")


def find(value, key):
    if isinstance(value, dict):
        if key in value:
            return value[key]
        value = list(value.values())
    if isinstance(value, list):
        for v in value:
            got = find(v, key)
            if got is not None:
                return got
    return None


def main():
    p = argparse.ArgumentParser()
    p.add_argument("cases", nargs="+", type=pathlib.Path)
    p.add_argument("--work", type=pathlib.Path, required=True)
    p.add_argument("--keep", action="store_true", help="write <case>/run")
    p.add_argument("--jobs", type=int, default=int(os.environ.get("TM_JOBS_SLOTS", "1")))
    a = p.parse_args()
    a.work.mkdir(parents=True, exist_ok=True)
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as pool:
        ends = list(pool.map(lambda c: run(c.resolve(), a.work.resolve()), a.cases))
    for case, out in zip(a.cases, ends):
        borrow(case, a.work.resolve(), out)
        if a.keep:
            keep(case.resolve(), a.work.resolve(), out)
        print(json.dumps(out), flush=True)


sys.exit(main())
