#!/usr/bin/env python3
"""Runs each case below with one or more slip binaries, builds the program
before and after the published change, and prints one line for each run.

    run.py --work DIR [--clang PATH] NAME=SLIP...
"""
import argparse, json, os, pathlib, shutil, subprocess

HERE = pathlib.Path(__file__).resolve().parent
# case: folder, flags of m.cpp and own.cpp, flags of dep.cpp, dep.cpp is a reader of the run
CASES = {
    "harmless, -DDEP_EXTRA=0": ("harmless", ["-DDEP_EXTRA=0"], None, False),
    "harmless, no flag": ("harmless", [], None, False),
    "owned, -D..=0, dep.cpp not in the run": ("owned-target", ["-DDEP_USES_OWN=0"], ["-DDEP_USES_OWN=1"], False),
    "owned, no flag, dep.cpp not in the run": ("owned-target", [], ["-DDEP_USES_OWN=1"], False),
    "owned, -D..=0, dep.cpp in the run": ("owned-target", ["-DDEP_USES_OWN=0"], ["-DDEP_USES_OWN=1"], True),
}
MODES = {
    "ordinary": [],
    "ladders": ["--site-ladders", "--judge-rounds", "20"],
    "judged": ["--judged-control", "--judge-rounds", "40"],
}


def sh(args, cwd, **env):
    return subprocess.run([str(a) for a in args], cwd=cwd, capture_output=True, text=True, env={**os.environ, **env})


def value(clang, std, units, src, out, extra):
    objects = []
    for name, flags in units:
        obj = out.with_name(out.name + "-" + pathlib.Path(name).stem + ".o")
        got = sh([clang, "-w", f"-std={std}", f"-I{src}/code", f"-I{src}", *flags, *extra, "-c", src / name, "-o", obj], src)
        if got.returncode:
            error = next((l for l in got.stderr.splitlines() if "error" in l), "")
            return f"does not compile ({name}: {error.split('error: ')[-1]})"
        objects.append(obj)
    if sh([clang, *objects, "-o", out], src).returncode:
        return "does not link"
    return str(sh([out], src).returncode)


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--work", required=True, type=pathlib.Path)
    args.add_argument("--clang", default="clang++")
    args.add_argument("--std", default="c++17,c++20")
    args.add_argument("--modes", default="ordinary,ladders")
    args.add_argument("slip", nargs="+")
    args = args.parse_args()
    for label, binary in (s.split("=", 1) for s in args.slip):
        for case, (folder, flags, dep, listed) in CASES.items():
            for std in args.std.split(","):
                for mode in args.modes.split(","):
                    for closed in (False, True):
                        name = "-".join([label, case, std, mode, str(closed)])
                        root = args.work / "".join(c if c.isalnum() else "_" for c in name)
                        if root.exists():
                            shutil.rmtree(root)
                        src = root / "src"
                        shutil.copytree(HERE / folder, src)
                        units = [("code/m.cpp", flags), ("code/own/own.cpp", flags)]
                        if dep is not None:
                            units.append(("dep/dep.cpp", dep))
                        listed_units = [u for u in units if listed or not u[0].startswith("dep/")]
                        database = [
                            {"directory": str(src), "file": str(src / n), "arguments": [args.clang, f"-std={std}", f"-I{src}/code", f"-I{src}", *f, "-c", str(src / n)]}
                            for n, f in listed_units
                        ]
                        (root / "cdb.json").write_text(json.dumps(database))
                        before = value(args.clang, std, units, src, root / "before", [])
                        run = sh(
                            [binary, "migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1", *MODES[mode],
                             *(["--closed-world"] if closed else []), "--db", "cdb.json", "--owned", src / "code", "--readonly", src / "dep",
                             "--store", "store", "--summary", "s.json", "--relative-to", src, "--patch", "patch", "--vfs", "vfs.json",
                             "--declared", "declared"], root, SLIP_HARNESS="1")
                        text = (root / "patch").read_text() if (root / "patch").exists() else ""
                        summary = json.loads((root / "s.json").read_text()) if (root / "s.json").exists() else {}
                        if not summary:
                            after = "slip failed: " + run.stderr[-200:]
                        elif not text.strip():
                            after = "nothing published"
                        else:
                            after = value(args.clang, std, units, src, root / "after", ["-ivfsoverlay", str(root / "vfs.json")])
                        gates = [r["publication"] for r in summary.get("rounds", []) if r.get("publication")]
                        last = gates[-1] if gates else {}
                        frozen = [pathlib.Path(o["main_path"]).name for o in summary.get("frozen_observers", [])]
                        print(f"{label} | {case} | {std} | {mode} | {'closed' if closed else 'open'} | {before} -> {after} | "
                              f"unverified {last.get('unverified')} | frozen {','.join(frozen) or '-'} | {summary.get('stop_reason')}", flush=True)
                        shutil.rmtree(root / "store", ignore_errors=True)


main()
