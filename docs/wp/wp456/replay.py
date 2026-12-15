"""Run the WP-456 LLVM 19 comparisons. See WP-456.md for inputs."""
import argparse
import json
import os
from pathlib import Path
import shlex
import subprocess


# (movers, pins, rounds, passed spellings) for control and treatment,
# followed by the expected outcome tier and indeterminate count on both.
CASES = {
    "Endian": ((44, 76, 3, 107), (120, 0, 1, 79), "verified", 0),
    "MD5": ((32, 352, 3, 119), (108, 276, 2, 102), "verified_by_outcome", 27),
    "CodeGenCoverage": ((300, 443, 3, 434), (376, 384, 3, 410), "not_verified", 462),
}


def check(folder, case, treatment, cases=CASES):
    summary = json.loads((folder / "summary.json").read_bytes())
    report = json.loads((folder / "verify-report.json").read_bytes())
    assert all(summary[k] == report[k] for k in ("plan", "overlay"))
    assert report["closed_world_effective"]
    assert summary["stop_reason"] == "refusal_free"
    assert report["observers"]["plan"] == report["observers"]["selected"] == 1
    assert report["outcome_verdict"] == cases[case][2]
    assert report["findings"]["total"] == cases[case][3]
    assert sum(row["indeterminate"] for row in report.get("not_verified", [])) == cases[case][3]
    if cases[case][2] == "verified":
        assert report["verdict"] == "verified"
    spellings = report["spellings"]
    assert spellings["passed"] == spellings["obligations"] and not spellings["failed"]
    movers = set(summary["sides"]["movers"])
    got = len(movers), summary["pins_added"], summary["rounds_run"], spellings["passed"]
    assert got == cases[case][int(treatment)], (case, got)
    return movers


def run(args, case, folder, binary, caller=None, rules="stay llvm::finish\n"):
    folder.mkdir(parents=True)
    root = args.llvm
    source = "MD5" if case == "Endian" or caller else case
    db = args.database.read_text().replace("$CORPUS/llvm", str(root))
    row, = [x for x in json.loads(db) if x["file"].endswith("/lib/Support/" + source + ".cpp")]
    ownership = ["--owned", root / "src/llvm", "--rebuilt", root / "build"]
    policy = []
    if case == "Endian" or caller:
        src = caller or Path(__file__).resolve().with_name("endian.cpp")
        row["command"] = row["command"].replace(row["file"], shlex.quote(str(src)))
        row["file"] = str(src)
        ownership.extend(["--owned", src])
        (folder / "policy").write_text(rules)
        policy = ["--policy", "policy"]
    (folder / "db.json").write_text(json.dumps([row]))

    def slip(*command, codes=(0,)):
        with (folder / (command[0] + ".log")).open("w") as log:
            proc = subprocess.run([binary, *command], cwd=folder, stdout=log,
                                  stderr=subprocess.STDOUT, env={**os.environ, "SLIP_HARNESS": "1"})
        assert proc.returncode in codes, (command[0], folder, proc.returncode)

    slip("migrate", "run", "--from", "llvm", "--to", "mason", *ownership,
         "--db", "db.json", "--store", "store", "--summary", "summary.json",
         "--declared", "declared.decl", "--vfs", "vfs.json", "--patch", "patch",
         "--closed-world", "--placement-assumptions", *policy, "--max-rounds", "8", "-j", "1")
    summary = json.loads((folder / "summary.json").read_bytes())
    cmd = shlex.split(row["command"])
    i = cmd.index("-o")
    del cmd[i:i+2]
    cmd.remove("-c")
    for image in ([], ["-ivfsoverlay", folder / "vfs.json"]):
        subprocess.run([*cmd, "-fsyntax-only", *image], cwd=row["directory"], check=True)
    common = ["--store", "store", "--plan", summary["plan"], "-j", "1"]
    slip("parse", *common, *ownership)
    slip("verify", *common, "--declared", "declared.decl", "--round", "1",
         "--overlay", summary["overlay"], "--report", "verify-report.json", codes=(0, 1, 4))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ["llvm", "database", "control", "probe", "output"]:
        parser.add_argument(field, type=Path)
    parser.add_argument("--case", choices=CASES, action="append")
    args = parser.parse_args()
    args.llvm = args.llvm.resolve()
    for case in args.case or CASES:
        results = []
        for label, binary in [("control", args.control), ("probe", args.probe)]:
            folder = args.output.resolve() / case / label
            run(args, case, folder, binary.resolve())
            results.append(check(folder, case, label == "probe"))
        control, probe = results
        assert control < probe and len(probe - control) == 76
        print(case, len(control), len(probe), CASES[case][2], flush=True)


if __name__ == "__main__":
    main()
