"""Replay the sources exported by wp285_export_sources through the three judges.

The output is JSON Lines, one record per source pair and target. It contains
syntax and object results, first diagnostics, symbol differences, and Slip's
verdict. The experiment uses files in the supplied scratch directory.
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import subprocess


def run(args, directory):
    result = subprocess.run(
        args, cwd=directory, text=True, encoding="utf-8", errors="replace",
        capture_output=True, timeout=90,
    )
    if result.returncode < 0:
        raise RuntimeError(f"{args[0]} terminated by signal {-result.returncode}")
    return result


def diagnostic(output):
    for line in output.splitlines():
        if "error: " in line:
            return line.split("error: ", 1)[1].replace("\t", " ")
    return ""


def symbols(readelf, obj, directory):
    output = run([readelf, "-sW", obj], directory)
    output.check_returncode()
    result = set()
    for line in output.stdout.splitlines():
        fields = line.split()
        if len(fields) < 8 or not fields[0].removesuffix(":").isdigit():
            continue
        _, _, _, kind, bind, visibility, index, name = fields[:8]
        if bind not in ("GLOBAL", "WEAK", "UNIQUE") or kind in ("FILE", "SECTION"):
            continue
        name = re.sub(r"6legacy|4acme", "scope", name)
        result.add((name, kind, bind, visibility, "UND" if index == "UND" else "DEF"))
    return result


def compiler(exe, compatibility, target, directory, label, readelf):
    flags = [exe, "-std=c++20", target, *compatibility]
    images = []
    for phase in ("pre", "post"):
        src = f"{phase}/m.cpp"
        syntax = run([*flags, "-fsyntax-only", src], directory)
        if syntax.returncode:
            error = diagnostic(syntax.stderr)
            if not error:
                raise RuntimeError(f"{label} {phase}: missing diagnostic: {syntax.stderr}")
            images.append(("R", error, set()))
            continue
        obj = f"{label}-{phase}.o"
        compiled = run([*flags, "-c", src, "-o", obj], directory)
        if compiled.returncode:
            error = diagnostic(compiled.stderr)
            if not error:
                raise RuntimeError(f"{label} {phase}: missing -c diagnostic: {compiled.stderr}")
            images.append(("C", error, set()))
            continue
        images.append(("S", "", symbols(readelf, obj, directory)))
        (directory / obj).unlink()
    (pre, pre_error, old), (post, error, new) = images
    difference = old ^ new if pre == post == "S" else set()
    if difference:
        post = "D"
    return {"pre": pre, "post": post, "pre_error": pre_error, "error": error,
            "removed": sorted(old - new) if difference else [],
            "added": sorted(new - old) if difference else []}


def slip(exe, target, directory):
    pre = directory / "pre"
    entry = {"directory": str(pre), "file": "m.cpp",
             "arguments": ["clang++", "-std=c++20", target, "-c", "m.cpp"]}
    (directory / "compile_commands.json").write_text(json.dumps([entry]))
    (directory / "rule").write_text("relocate legacy => :: acme\n")
    parsed = run([exe, "parse", "--db", "compile_commands.json", "--store", "store",
                  "--owned", "pre", "-j", "1"], directory)
    plans = [line.split()[1] for line in parsed.stdout.splitlines() if line.startswith("plan ")]
    if parsed.returncode not in (0, 1) or len(plans) != 1:
        raise RuntimeError(f"parse: {parsed.stdout}\n{parsed.stderr}")
    root = ["--root", "pre", "--post", "post"]
    common = ["--plan", plans[0], "--store", "store"]
    declared = run([exe, "declare", *common, "--from", "rule", "--out", "declared",
                    "--owned", "pre", *root], directory)
    if declared.returncode:
        return {"verdict": "declare_failed", "code": declared.returncode,
                "error": declared.stderr.splitlines()[0] if declared.stderr else ""}
    report = directory / "report.json"
    report.unlink(missing_ok=True)
    verified = run([exe, "verify", *common, "--declared", "declared", *root,
                    "--report", str(report), "-j", "1"], directory)
    if verified.returncode not in (0, 1, 4) or not report.is_file():
        raise RuntimeError(f"verify: {verified.stdout}\n{verified.stderr}")
    result = json.loads(report.read_text())
    return {"verdict": result["verdict"], "code": verified.returncode,
            "groups": [[g["kind"], g["name"]] for g in result["findings"]["groups"]]}



def historical_pins(path):
    """Keep the WP-268 owners tied to its four-column target inventory."""
    owners = {}
    for line in path.read_text().splitlines():
        if line.startswith(("#", "shape\t")):
            continue
        key, clang, slip_outcome, *_, owner = line.split("\t")
        for target, c, s in zip(("xa", "aa", "xl", "al"), clang, slip_outcome, strict=True):
            if c in "RCD" and s == "V":
                owners[f"{key}-{target}"] = owner
    return owners


def new_owner(row):
    family, _, entity, position, _ = row["key"].split("-")
    clang = row["clang"]
    if family in ("unav", "sfut", "obs") and entity in ("ctmem", "ctsm") and position == "redb":
        return "WP-4468"
    if family in ("unav", "sfut", "obs", "fut"):
        return "WP-4306+AVAILABILITY" if clang["post"] == "D" else "WP-4306"
    if family in ("err", "warn"):
        if entity == "fnspec":
            return "WP-4450"
        return "WP-4308+ERROR" if clang["post"] == "C" else "WP-4308"
    if family == "bare":
        return "WP-4415"
    if family == "reinit":
        return "WP-4370"
    if family in ("ptt", "att") and ("implicit this argument" in clang["error"]
                                     or "is out of bounds" in clang["error"]):
        return "WP-4467"
    if row["kiln22"]["post"] == "S" and row["kiln19"]["post"] == "R":
        return "WP-284"
    if family in ("ptt", "att", "tacq", "tacqs") and row["kiln22"]["post"] == "R":
        return "WP-4307"
    raise ValueError(f"unassigned wrong answer: {row}")


def fnv(hash_value, data):
    for byte in data:
        hash_value = ((hash_value ^ byte) * 0x0000_0100_0000_01B3) & 0xFFFF_FFFF_FFFF_FFFF
    return hash_value


def render(args):
    if not all((args.historical, args.kiln_revision, args.slip_revision, args.pin_revision)):
        raise ValueError("rendering needs historical evidence and all three revisions")
    owners = historical_pins(args.historical)
    new = set((args.cases / "new-keys.txt").read_text().splitlines())
    expected = {d.name for d in args.cases.iterdir() if (d / "flags").is_file()}
    source_hash = evidence_hash = 0xCBF2_9CE4_8422_2325
    observed = set()
    records = []
    counts = {}
    replay = (json.loads(line) for line in args.output.read_text().splitlines())
    for row in sorted(replay, key=lambda row: row["key"]):
        if "replay_error" in row:
            raise ValueError(f"{row['key']}: {row['replay_error']}")
        key = row["key"]
        if key in observed:
            raise ValueError(f"duplicate evidence key {key}")
        observed.add(key)
        case = args.cases / key
        for source in (key.encode(), (case / "pre/m.cpp").read_bytes(), (case / "post/m.cpp").read_bytes()):
            source_hash = fnv(fnv(source_hash, source), b"\0")
        compilers = [row[name] for name in ("clang", "kiln22", "kiln19")]
        checked = row["slip"]
        letter = {("verified", 0): "V", ("not_verified", 1): "N",
                  ("incomplete", 4): "I"}.get((checked["verdict"], checked["code"]))
        if checked["verdict"] == "declare_failed":
            letter = "P"
        if letter is None:
            raise ValueError(f"{key}: unknown Slip exit/verdict: {checked}")
        clang = compilers[0]
        owner = "-"
        if clang["pre"] == "S" and clang["post"] in "RCD" and letter == "V":
            owner = new_owner(row) if key in new else owners[key]
            counts[owner] = counts.get(owner, 0) + 1
        elif key in owners:
            raise ValueError(f"{key}: a historical pin changed its outcome")
        pre_errors = "; ".join(f"{name}: {c['pre_error']}"
                               for name, c in zip(("clang", "kiln22", "kiln19"), compilers, strict=True)
                               if c["pre_error"])
        difference = {name: [c["removed"], c["added"]]
                      for name, c in zip(("clang", "kiln22", "kiln19"), compilers, strict=True)
                      if c["removed"] or c["added"]}
        record = "\t".join([
            key, *(c["pre"] + c["post"] for c in compilers), letter,
            *(c["error"] or "-" for c in compilers), pre_errors or "-", owner,
            json.dumps(difference, separators=(",", ":")) if difference else "-",
        ]) + "\n"
        evidence_hash = fnv(evidence_hash, record.encode())
        records.append(record)
    if observed != expected:
        raise ValueError(f"incomplete replay. missing={expected - observed}, extra={observed - expected}")
    header = [
        "# WP-285 attribute neighbours, including the regenerated WP-268 FR4 inventory.",
        f"# Clang 19.1.7. Slip {args.slip_revision} with Kiln {args.pin_revision}.",
        f"# Kiln main {args.kiln_revision} at -fclang-compat=22 and =19.",
        "# Compiler letters are pre and post: S = compiles, R = syntax reject,",
        "# C = object emission reject, D = external symbol identities or bindings differ.",
        "# Slip: V = verified, N = not_verified, I = incomplete, P = pre declaration refused.",
        "# The symbol column gives [removed,added] entries after mapping legacy to acme.",
        "# A pin names the owner for each post R/C/D with a compiling Clang pre and Slip V.",
        f"# sources-fnv1a64 {source_hash:016x}",
        f"# records-fnv1a64 {evidence_hash:016x}",
        "shape\tclang\tkiln22\tkiln19\tslip\tclang_error\tkiln22_error\tkiln19_error\tpre_error\towner\tsymbols",
    ]
    args.render.write_text("\n".join(header) + "\n" + "".join(records))
    print(json.dumps(counts, sort_keys=True))
    return 0

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--clang", default="clang++-19")
    parser.add_argument("--readelf", default="llvm-readelf-19")
    parser.add_argument("--kiln")
    parser.add_argument("--slip")
    parser.add_argument("--render", type=Path)
    parser.add_argument("--historical", type=Path)
    parser.add_argument("--kiln-revision")
    parser.add_argument("--slip-revision")
    parser.add_argument("--pin-revision")
    parser.add_argument("--workers", type=int, default=12)
    parser.add_argument("--only", default="", help="only keys containing this substring")
    args = parser.parse_args()
    if args.render:
        return render(args)
    if not args.kiln or not args.slip:
        parser.error("replay needs both --kiln and --slip")
    if args.workers <= 0:
        parser.error("--workers must be positive")
    cases = sorted(d for d in args.cases.resolve().iterdir()
                   if (d / "flags").is_file() and args.only in d.name)
    if not cases:
        parser.error("no exported cases selected")
    os.environ["LC_ALL"] = "C"

    def replay(directory):
        target = (directory / "flags").read_text().strip()
        evidence = {"key": directory.name}
        try:
            evidence["clang"] = compiler(args.clang, [], target, directory, "clang", args.readelf)
            for compat in (22, 19):
                label = f"kiln{compat}"
                evidence[label] = compiler(args.kiln, [f"-fclang-compat={compat}"], target,
                                           directory, label, args.readelf)
            evidence["slip"] = slip(args.slip, target, directory)
        except (OSError, subprocess.SubprocessError, RuntimeError, KeyError, ValueError) as error:
            evidence["replay_error"] = str(error)
        return evidence

    count = 0
    with args.output.open("w") as output, ThreadPoolExecutor(max_workers=args.workers) as pool:
        for i, evidence in enumerate(pool.map(replay, cases), 1):
            output.write(json.dumps(evidence, sort_keys=True) + "\n")
            output.flush()
            count += "replay_error" in evidence
            if i % 100 == 0 or i == len(cases):
                print(f"{i}/{len(cases)} cases, {count} replay errors", flush=True)
    return 1 if count else 0


if __name__ == "__main__":
    raise SystemExit(main())
