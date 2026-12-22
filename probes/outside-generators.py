#!/usr/bin/env python3
"""Find recorded outside readers of generated files in an LLVM closure.

Usage: python3 outside-generators.py ROOT MANIFEST CLOSURE [--scan --jobs 2]
The three input paths are absolute. MANIFEST contains corpus-relative paths
under build/include or build/lib. CLOSURE contains absolute main-file paths.
One path per line. The only output file is stdout (JSON). No build or CMake
target is invoked. --scan uses the database's GCC/Clang driver, only on
outside commands without usable depfiles. Run only on a trusted database.

A depfile records the kept build, not a fresh verification of flag or file
contents. A scan records current preprocessing. Missing commands cannot
establish exclusivity. Coverage is limited to the compilation database,
including preprocessed assembly. Reader membership is by canonical main path.
"""
import argparse
import collections
import concurrent.futures
import functools
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys

SCAN_TARGET = "__slip_dependencies__"
DRIVER = re.compile(r"(?:[\w.+-]+-)?(?:clang\+\+|clang|g\+\+|gcc|cc|c\+\+)(?:-[\d.]+)?$")
JOIN = re.compile(r"\\\r?\n")
ESCAPE = re.compile(r"\\([\s#:\\])|\$\$")
TOKEN = re.compile(r"(?:\\.|[^\s\\])+")
COMMENT = re.compile(r"(?<!\\)#")
DELIMITER = re.compile(r"(?<!\\):")
AMBIGUOUS = object()


@functools.lru_cache(maxsize=262144)
def canonical(path):
    return os.path.realpath(path)


def full(directory, path):
    return canonical(path if os.path.isabs(path) else os.path.join(directory, path))


def words(text):
    if "\\" not in text and "$" not in text:
        return text.split()
    return [ESCAPE.sub(lambda m: m[1] or "$", word) for word in TOKEN.findall(text)]


def rules(text):
    """GCC/Clang Make output, including continuations, escaped names and -MP."""
    for line in JOIN.sub(" ", text).splitlines():
        if "#" in line:
            line = COMMENT.split(line, 1)[0]
        if not line.strip():
            continue
        split = DELIMITER.search(line)
        if not split:
            raise ValueError("invalid make rule")
        targets = words(line[:split.start()])
        deps = words(line[split.end():])
        if deps:
            yield targets, deps


def argv_for(row):
    args = row["arguments"] if "arguments" in row else shlex.split(row["command"])
    if not args or not all(isinstance(a, str) for a in args):
        raise ValueError("missing compiler command")
    return tuple(args)


def option(args, flag):
    result = None
    for i, a in enumerate(args):
        if a == flag:
            if i + 1 >= len(args):
                raise ValueError("missing argument to " + flag)
            result = args[i + 1]
        elif a.startswith(flag) and not (flag == "-o" and a.startswith(("-objc", "-openmp"))):
            result = a[len(flag):]
    return result


def describe(index, row):
    directory = canonical(row["directory"])
    main = full(directory, row["file"])
    result = dict(index=index, directory=directory, main=main, output=None, paths=[])
    try:
        args = argv_for(row)
        result["args"] = args
        output = row.get("output") or option(args, "-o")
        if output:
            result["output"] = full(directory, output)
        explicit = option(args, "-MF")
        if explicit and explicit != "-":
            result["paths"].append(full(directory, explicit))
        elif output:
            # CMake Unix Makefiles writes foo.cpp.o.d. Compiler defaults
            # without -MF may instead replace the object extension with .d.
            result["paths"] = [result["output"] + ".d", os.path.splitext(result["output"])[0] + ".d"]
    except (ValueError, KeyError, TypeError) as error:
        result["error"] = str(error)
    return result


def scan_args(command):
    args = list(command["args"])
    while args and os.path.basename(args[0]) in ("ccache", "sccache", "distcc"):
        args.pop(0)
    if not args or not DRIVER.fullmatch(os.path.basename(args[0])):
        raise ValueError("unsupported compiler or wrapper")
    result = [args[0]]
    skip = False
    for a in args[1:]:
        if skip:
            skip = False
        elif a in ("-o", "-MF", "-MT", "-MQ", "-MJ", "--output", "--serialize-diagnostics"):
            skip = True
        elif a in ("-c", "-S", "-E", "-M", "-MD", "-MM", "-MMD", "-MG", "-MP", "-MV", "-fsyntax-only"):
            continue
        elif a.startswith(("-MF", "-MT", "-MQ", "-MJ", "--output=", "--serialize-diagnostics=")):
            continue
        elif a.startswith("-o") and not a.startswith(("-objc", "-openmp")):
            continue
        elif a in ("--", "-Xclang", "-Xpreprocessor", "-cc1", "-load", "-mllvm") or a.startswith(
            ("@", "-Wp,", "-save-temps", "--save-temps", "-ftime-trace", "-fmodules",
             "-fmodule-", "-fplugin", "-fpass-plugin", "-fprofile-", "-fdiagnostics-file",
             "-fdiagnostics-format=", "-fsave-", "-fdump-", "-serialize-", "-gen-", "-specs=")
        ):
            raise ValueError("unsupported scan option " + a)
        else:
            result.append(a)
    if skip:
        raise ValueError("incomplete compiler option")
    return result + ["-M", "-MT", SCAN_TARGET, "-MF", "-"]


def scan(command, timeout):
    env = os.environ.copy()
    for key in ("DEPENDENCIES_OUTPUT", "SUNPRO_DEPENDENCIES", "CLANG_MODULE_CACHE_PATH",
                "CC_PRINT_OPTIONS", "CC_PRINT_HEADERS", "CC_LOG_DIAGNOSTICS", "CC_PRINT_PROC_STAT"):
        env.pop(key, None)
    proc = subprocess.run(scan_args(command), cwd=command["directory"], env=env, timeout=timeout,
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if proc.returncode:
        message = os.fsdecode(proc.stderr).strip().splitlines()
        raise ValueError(f"scan exit {proc.returncode}: " + " ".join(message[:3])[:500])
    return os.fsdecode(proc.stdout)


def inspect(command, build, wanted, owners, opts):
    directory, main, obj = (command[k] for k in ("directory", "main", "output"))
    row = {k: command[k] for k in ("index", "main", "output")}

    def matching(text, scanned):
        matches = []
        for targets, dependencies in rules(text):
            if scanned:
                target_ok = targets == [SCAN_TARGET]
            else:
                target_ok = any(full(directory, t) == obj or full(build, t) == obj for t in targets)
            if not target_ok:
                continue
            # Relative prerequisite names in individual .d files refer to
            # the compilation directory. CMake may spell its -MT from build/.
            if not dependencies or full(directory, dependencies[0]) != main:
                continue
            hits = set()
            for path in dependencies[1:]:
                key = full(directory, path)
                if key in wanted:
                    hits.update(wanted[key])
            matches.append(hits)
        if len(matches) != 1:
            raise ValueError(f"{len(matches)} rules match object and main")
        return sorted(matches[0])

    if "error" in command:
        return dict(row, source="missing", reason=command["error"])
    failures = []
    if not obj:
        failures.append("no object path")
    elif "-MMD" in command["args"] or "-MM" in command["args"]:
        failures.append("user-only prerequisites omit system headers")
    else:
        for path in command["paths"]:
            if owners[path] is AMBIGUOUS:
                failures.append("depfile shared by distinct commands")
                continue
            try:
                data = Path(path).read_bytes()
                hits = matching(os.fsdecode(data), False)
                return dict(row, source="depfile", depfile=path, hits=hits)
            except FileNotFoundError:
                continue
            except (OSError, ValueError) as error:
                failures.append(f"{path}: {error}")
    if not failures:
        failures.append("depfile not found")
    if opts.scan:
        try:
            hits = matching(scan(command, opts.timeout), True)
            return dict(row, source="scan", hits=hits, fallback=failures)
        except (OSError, ValueError, subprocess.TimeoutExpired) as error:
            failures.append(str(error)[:600])
    return dict(row, source="missing", reason=" | ".join(failures), tried=command["paths"])


def lines(path):
    return [p for p in os.fsdecode(path.read_bytes()).splitlines() if p]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("root", "manifest", "closure"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--scan", action="store_true", help="run -M only for uncovered outside commands")
    parser.add_argument("--jobs", type=int, default=1, help="parallel readers/scanners (default 1)")
    parser.add_argument("--timeout", type=int, default=180, help="seconds per scan")
    opts = parser.parse_args()
    if not all(path.is_absolute() for path in (opts.root, opts.manifest, opts.closure)):
        parser.error("root, manifest and closure list must be absolute paths")
    if opts.jobs < 1 or opts.timeout < 1:
        parser.error("jobs and timeout must be positive")
    root = opts.root.resolve()
    build = root / "build"
    db = build / "compile_commands.json"
    manifest = set(lines(opts.manifest))
    mains = lines(opts.closure)
    if not mains or any(not os.path.isabs(p) for p in mains):
        parser.error("closure must list absolute main paths")
    if not manifest or any(not p.startswith(("build/include/", "build/lib/"))
                           or os.path.normpath(p) != p for p in manifest):
        parser.error("manifest must list normalized build/include/ or build/lib/ paths")
    wanted = collections.defaultdict(list)
    for p in sorted(manifest):
        wanted[full(root, p)].append(p)
    inside = {canonical(p) for p in mains}
    rows = json.loads(db.read_bytes())
    if not isinstance(rows, list) or not rows:
        parser.error("empty or malformed compilation database")
    for i, row in enumerate(rows):
        if not row.get("file") or not os.path.isabs(row.get("directory", "")):
            parser.error(f"database entry {i} lacks a main or absolute directory")
    commands = [describe(i, row) for i, row in enumerate(rows)]
    owners = {}
    for cmd in commands:
        identity = (cmd["directory"], cmd["main"], cmd["args"], cmd["output"]) if "args" in cmd else None
        for path in cmd["paths"]:
            if owners.setdefault(path, identity) != identity:
                owners[path] = AMBIGUOUS
    outside = [cmd for cmd in commands if cmd["main"] not in inside]
    absent = sorted(inside - {cmd["main"] for cmd in commands})
    with concurrent.futures.ThreadPoolExecutor(max_workers=opts.jobs) as pool:
        results = list(pool.map(functools.partial(inspect, build=build, wanted=wanted, owners=owners, opts=opts), outside))
    counts = collections.Counter(r["source"] for r in results)
    missing = [r for r in results if r["source"] == "missing"]
    shared = collections.defaultdict(list)
    for row in results:
        for name in row.get("hits", []):
            shared[name].append({k: row[k] for k in ("index", "main", "output", "source", "depfile") if k in row})
    unseen = sorted(manifest - shared.keys())
    unavailable = sorted(p for p in manifest if not (root / p).is_file())
    complete = not (missing or absent or unavailable)
    report = {
        "database": str(db),
        "scope": "Outside means canonical main absent from closure list. Indices are zero-based database rows. Depfiles describe the kept build. Scans describe current preprocessing.",
        "coverage_complete": complete,
        "counts": {
            "database_commands": len(commands), "closure_mains": len(inside),
            "closure_commands": len(commands) - len(outside), "outside_commands": len(outside),
            "outside_mains": len({cmd["main"] for cmd in outside}),
            "depfile_commands": counts["depfile"], "scan_commands": counts["scan"],
            "missing_commands": len(missing), "manifest_files": len(manifest),
            "shared_files": len(shared), "no_outside_evidence": len(unseen),
        },
        "shared": [{"path": name, "outside_commands": len(witnesses),
                    "outside_mains": len({w["main"] for w in witnesses}), "witnesses": witnesses}
                   for name, witnesses in sorted(shared.items())],
        "no_outside_evidence": unseen,
        "missing_commands": missing,
        "closure_mains_absent_from_database": absent,
        "manifest_files_missing_on_disk": unavailable,
    }
    json.dump(report, sys.stdout, sort_keys=True, indent=2)
    print()


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError) as exc:
        sys.exit(f"outside-generators: {exc}")
