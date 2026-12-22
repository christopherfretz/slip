#!/usr/bin/env python3
"""Regenerate bench/ci-shards.toml from a green CI run's gate artifacts.

    python3 -I .github/scripts/rebalance-shards.py <artifacts-dir> [--run-id <id> --date <YYYY-MM-DD>] [--output bench/ci-shards.toml]

Reads the downloaded `gate-test` and `gate-kiln-*` artifacts (and
`runner-timing/runner-timing.json`, or `--run-id <id> --date <YYYY-MM-DD>`
when absent) of a green GitHub Actions run:
  - `accounting/{test,kiln}.*-of-*.json` for the complete binary set;
  - `slip-ci-times.json` for per-binary / per-part wall seconds;
  - `record.json` for per-shard CPU seconds, exit status and host vCPU count;
  - `gate.log` for clippy duration on shard 1 and libtest's
    `has been running for over 60 seconds` lines.

When a shard's `record.json` shows substantial excess CPU seconds over the sum
of its binary wall times (for example an unsplit multi-test binary running with
`RUST_TEST_THREADS > 1` on a solo tail), the excess is attributed to that
dominant multi-test binary so all weights are on one CPU-equivalent scale.
Binaries in a sharded step at or above `SPLIT_THRESHOLD_SECONDS` are placed in
`[split]` with their over-60-second tests named in `[tests]`.

Exits non-zero if required artifacts are missing, run identity or date is
missing (neither `runner-timing/runner-timing.json` nor `--run-id` + `--date`),
any slice failed, or any accounted binary lacks a timing entry.
"""
import argparse
import collections
import json
import pathlib
import re
import sys

ACCOUNTING_RE = re.compile(r"^(test|kiln)\.([0-9]+)-of-([0-9]+)\.json$")
RUNNING_RE = re.compile(r"^Running (\S+) \(([^)]+)\)")
OVER60_RE = re.compile(r"^test (\S+) has been running for over 60 seconds$")
FINISHED_TEST_RE = re.compile(r"^test (\S+) \.\.\. (ok|ignored|FAILED)\b")
CLIPPY_FINISHED_RE = re.compile(
    r"Finished `dev` profile \[[^\]]+\] target\(s\) in (?:(\d+)m )?([0-9.]+)s"
)

DEFAULT_BINARY_SECONDS = 30.0
MIN_BINARY_SECONDS = 0.1
SPLIT_THRESHOLD_SECONDS = 200.0
OVER60_FLOOR_SECONDS = 60.0
DEFAULT_RUNNER = "ubuntu-24.04-arm"


def binary_key(item):
    """The timing key `<package>::<kind>::<target>` an accounting item belongs to."""
    return "::".join(item.split("::")[:3])


def header_to_key(line):
    """Map a libtest `Running <src> (<exe>)` header to its timing key, or None."""
    m = RUNNING_RE.match(line)
    if not m:
        return None
    src, exe = m.group(1), m.group(2)
    exe_base = pathlib.Path(exe).name.rsplit("-", 1)[0]
    parts = src.split("/")
    if len(parts) >= 4 and parts[0] == "crates":
        pkg = parts[1]
        if parts[2] == "src" and parts[3] == "lib.rs":
            return f"{pkg}::lib::{pkg}"
        if parts[2] == "src" and parts[3] == "main.rs":
            return f"{pkg}::bin::{exe_base}"
        if parts[2] == "tests":
            return f"{pkg}::test::{parts[3].removesuffix('.rs')}"
    if len(parts) >= 3 and parts[0] == "xtask":
        if parts[1] == "src" and parts[2] == "lib.rs":
            return "xtask::lib::xtask"
        if parts[1] == "src" and parts[2] == "main.rs":
            return "xtask::bin::xtask"
        if len(parts) >= 4 and parts[1] == "src" and parts[2] == "bin":
            return f"xtask::bin::{parts[3].removesuffix('.rs')}"
        if parts[1] == "tests":
            return f"xtask::test::{parts[2].removesuffix('.rs')}"
    return None


def parse_gate_log(text, parse_clippy=False):
    """Return `(over60_by_bin, tests_by_bin, clippy_wall_seconds)` from one gate.log."""
    over60 = collections.defaultdict(list)
    tests = collections.defaultdict(list)
    clippy_wall = 0.0
    if parse_clippy:
        m = CLIPPY_FINISHED_RE.search(text)
        if m:
            clippy_wall = int(m.group(1) or 0) * 60.0 + float(m.group(2))
    cur = None
    for line in text.splitlines():
        if line.startswith("Running "):
            cur = header_to_key(line)
        elif line.startswith(("kiln: accounted ", "test: accounted ")):
            cur = None
        elif cur is not None:
            m60 = OVER60_RE.match(line)
            if m60:
                over60[cur].append(m60.group(1))
                continue
            mt = FINISHED_TEST_RE.match(line)
            if mt:
                tests[cur].append(mt.group(1))
    return over60, tests, clippy_wall


def load_artifacts(artifacts_dir):
    """Load records, accounting binaries, slip-ci-times, gate logs and run metadata."""
    root = pathlib.Path(artifacts_dir)
    if not root.is_dir():
        raise ValueError(f"artifacts directory does not exist: {root}")

    records = {}
    times_by_job = {}
    logs_by_job = {}
    accounting_bins = {}

    for rec_path in sorted(root.glob("gate-*/record.json")):
        job_dir = rec_path.parent
        rec = json.loads(rec_path.read_text(encoding="utf-8"))
        job = rec.get("job")
        if not isinstance(job, str) or not job:
            raise ValueError(f"{rec_path}: missing job name")
        if rec.get("exit_status") != 0 or isinstance(rec.get("exit_status"), bool):
            raise ValueError(f"{rec_path}: job `{job}` did not exit 0 ({rec.get('exit_status')!r})")
        records[job] = rec

        times_path = job_dir / "slip-ci-times.json"
        if times_path.is_file():
            raw_times = json.loads(times_path.read_text(encoding="utf-8"))
            if not isinstance(raw_times, dict):
                raise ValueError(f"{times_path}: expected JSON object")
            parsed_times = {}
            for k, v in raw_times.items():
                if not isinstance(v, (int, float)) or isinstance(v, bool) or v < 0:
                    raise ValueError(f"{times_path}: invalid duration for `{k}`: {v!r}")
                parsed_times[k] = float(v)
            times_by_job[job] = parsed_times

        log_path = job_dir / "gate.log"
        if log_path.is_file():
            logs_by_job[job] = log_path.read_text(encoding="utf-8", errors="replace")

        acc_dir = job_dir / "accounting"
        if acc_dir.is_dir():
            for acc_path in sorted(acc_dir.glob("*.json")):
                m = ACCOUNTING_RE.match(acc_path.name)
                if not m:
                    continue
                step = m.group(1)
                acc = json.loads(acc_path.read_text(encoding="utf-8"))
                items = acc.get("items")
                if not isinstance(items, list) or not items:
                    raise ValueError(f"{acc_path}: empty or missing `items`")
                bins = sorted({binary_key(i) for i in items})
                if step in accounting_bins and accounting_bins[step] != bins:
                    raise ValueError(f"{acc_path}: binary set disagrees with another slice of `{step}`")
                accounting_bins[step] = bins

    for req_step in ("test", "kiln"):
        if req_step not in accounting_bins:
            raise ValueError(f"missing accounting files for step `{req_step}`")

    kiln_jobs = sorted(
        (j for j in records if j == "kiln" or j.startswith("kiln-")),
        key=lambda j: (0, int(j.split("-", 1)[1])) if j.startswith("kiln-") and j.split("-", 1)[1].isdigit() else (1, 0),
    )
    if not kiln_jobs:
        raise ValueError("no `kiln` job records found")
    if "test" not in records:
        raise ValueError("no `test` job record found")

    for j in ["test", *kiln_jobs]:
        if j not in times_by_job:
            raise ValueError(f"missing slip-ci-times.json for job `{j}`")
        if j not in logs_by_job:
            raise ValueError(f"missing gate.log for job `{j}`")

    meta = {"run_id": None, "date": None}
    for timing_path in sorted(root.rglob("runner-timing.json")):
        rt = json.loads(timing_path.read_text(encoding="utf-8"))
        if isinstance(rt.get("run_id"), int):
            meta["run_id"] = str(rt["run_id"])
        created = rt.get("created_at")
        if isinstance(created, str) and len(created) >= 10:
            meta["date"] = created[:10]
        break

    return {
        "records": records,
        "times_by_job": times_by_job,
        "logs_by_job": logs_by_job,
        "accounting_bins": accounting_bins,
        "kiln_jobs": kiln_jobs,
        "meta": meta,
    }


def compute_table(data, *, run_id=None, date=None, runner=DEFAULT_RUNNER):
    """Compute cost table fields and formatted TOML text from loaded artifacts."""
    records = data["records"]
    times_by_job = data["times_by_job"]
    logs_by_job = data["logs_by_job"]
    accounting_bins = data["accounting_bins"]
    kiln_jobs = data["kiln_jobs"]

    run_id = run_id or data["meta"]["run_id"]
    if not run_id:
        raise ValueError(
            "missing run identity: provide runner-timing/runner-timing.json or --run-id <id>"
        )
    date = date or data["meta"]["date"]
    if not date:
        raise ValueError(
            "missing run date: provide runner-timing/runner-timing.json or --date <YYYY-MM-DD>"
        )

    host = records[kiln_jobs[0]].get("host") or {}
    nproc = int(host.get("nproc") or 4)
    if nproc < 1:
        raise ValueError(f"invalid host nproc: {nproc}")

    # Effective CPU-seconds per wall-second on a saturated runner.
    eff_conc = round(max(1.0, nproc * 0.875), 1)

    over60_by_part = {}
    tests_by_part = {}
    clippy_wall = 0.0
    for idx, j in enumerate(kiln_jobs):
        o60, tests, cw = parse_gate_log(logs_by_job[j], parse_clippy=(idx == 0))
        if idx == 0:
            clippy_wall = cw
        for b, lst in o60.items():
            over60_by_part[(b, j)] = lst
        for b, lst in tests.items():
            tests_by_part[(b, j)] = lst

    # Baseline fixed build CPU per kiln shard (xtask + cargo test --no-run + doc tests).
    build_baselines = []
    for idx, j in enumerate(kiln_jobs):
        cpu = records[j].get("cpu_seconds")
        if not isinstance(cpu, (int, float)) or isinstance(cpu, bool):
            continue
        bs = sum(times_by_job[j].values())
        clippy_cpu = clippy_wall * 2.5 if idx == 0 else 0.0
        build_baselines.append(max(0.0, float(cpu) - bs - clippy_cpu))
    build_cpu = min(build_baselines) if build_baselines else None

    part_wall = {}
    part_cpu = {}
    bin_weights = collections.defaultdict(float)

    # `test` step binaries (unsharded).
    for raw_k, sec in times_by_job["test"].items():
        base = raw_k.split("#", 1)[0]
        bin_weights[base] += sec

    # `kiln` step binaries, attributing excess multi-threaded solo-tail CPU.
    for idx, j in enumerate(kiln_jobs):
        j_times = times_by_job[j]
        bs = sum(j_times.values())
        dom_base = None
        excess = 0.0
        cpu = records[j].get("cpu_seconds")
        if build_cpu is not None and isinstance(cpu, (int, float)) and not isinstance(cpu, bool):
            clippy_cpu = clippy_wall * 2.5 if idx == 0 else 0.0
            excess = max(0.0, float(cpu) - build_cpu - clippy_cpu - bs)
            if excess > 0.25 * max(1.0, bs) and j_times:
                top_k, top_s = max(j_times.items(), key=lambda kv: kv[1])
                base_top = top_k.split("#", 1)[0]
                step_wall = float((records[j].get("steps") or {}).get("kiln") or 0.0)
                test_wall_est = max(1.0, step_wall - (clippy_wall if idx == 0 else 0.0) - 100.0)
                if top_s > 0.5 * test_wall_est and len(tests_by_part.get((base_top, j), ())) > 1:
                    dom_base = base_top

        for raw_k, sec in j_times.items():
            base = raw_k.split("#", 1)[0]
            cal = min(sec * nproc, sec + excess) if base == dom_base else sec
            part_wall[(base, j)] = sec
            part_cpu[(base, j)] = cal
            bin_weights[base] += cal

    all_accounted = sorted(set(accounting_bins["test"]) | set(accounting_bins["kiln"]))
    missing = [b for b in all_accounted if b not in bin_weights]
    if missing:
        raise ValueError(f"accounted binaries missing from slip-ci-times.json: {missing}")

    kiln_bins = set(accounting_bins["kiln"])
    split_bins = sorted(b for b in kiln_bins if bin_weights[b] >= SPLIT_THRESHOLD_SECONDS)

    # Named heavy tests for split binaries.
    tests_by_bin = collections.defaultdict(set)
    for (b, _j), names in tests_by_part.items():
        tests_by_bin[b].update(names)

    test_weights = {}
    for b in split_bins:
        for j in kiln_jobs:
            o60 = over60_by_part.get((b, j), [])
            if not o60:
                continue
            pw = part_wall[(b, j)]
            pc = part_cpu[(b, j)]
            finished_names = tests_by_part.get((b, j), [])
            if len(o60) == 1:
                test_weights[f"{b}::{o60[0]}"] = round(max(OVER60_FLOOR_SECONDS, pw), 1)
            elif len(finished_names) <= 2 * nproc:
                # Small concurrent part: all tests start near t=0; the last
                # >60s test to finish sets the part's wall time.
                pos = {name: i for i, name in enumerate(finished_names)}
                ordered = sorted(o60, key=lambda name: (pos.get(name, -1), name))
                test_weights[f"{b}::{ordered[-1]}"] = round(max(OVER60_FLOOR_SECONDS, pw), 1)
                earlier_w = round(max(OVER60_FLOOR_SECONDS, min(pw, 60.0 + 0.15 * max(0.0, pw - 60.0))), 1)
                for name in ordered[:-1]:
                    test_weights[f"{b}::{name}"] = earlier_w
            else:
                per = round(max(OVER60_FLOOR_SECONDS, min(pw, pc * 0.5 / len(o60))), 1)
                for name in o60:
                    test_weights[f"{b}::{name}"] = per

    # Ensure every split binary's weight is at least its named tests plus 0.1s per remaining test.
    final_binaries = {}
    for b in all_accounted:
        w = bin_weights[b]
        if b in split_bins:
            prefix = f"{b}::"
            named_sum = sum(v for k, v in test_weights.items() if k.startswith(prefix))
            named_cnt = sum(1 for k in test_weights if k.startswith(prefix))
            unnamed_cnt = max(0, len(tests_by_bin[b]) - named_cnt)
            w = max(w, named_sum + MIN_BINARY_SECONDS * unnamed_cnt)
        final_binaries[b] = round(max(MIN_BINARY_SECONDS, w), 1)

    fixed_kiln = round(clippy_wall * eff_conc, 1) if clippy_wall > 0.0 else 0.0

    # Decide concurrency: if every shard is CPU-load-bound rather than
    # single-item-tail-bound (mean slice load / eff_conc > heaviest single item),
    # pure load balancing (`concurrency = 1`) spreads heavy split tests evenly
    # across every slice; otherwise keep `eff_conc` so short items pack beside
    # the tail item.
    total_kiln_load = fixed_kiln + sum(final_binaries[b] for b in kiln_bins)
    max_single_item = max(
        [final_binaries[b] for b in kiln_bins if b not in split_bins]
        + list(test_weights.values()),
        default=0.0,
    )
    n_shards = max(1, len(kiln_jobs))
    mean_slice_wall = (total_kiln_load / n_shards) / eff_conc
    concurrency = 1.0 if mean_slice_wall > max_single_item else eff_conc

    lines = [
        "# Expected CPU-equivalent seconds per test binary on the CI runner, for",
        "# `cargo xtask ci --shard K/N` (spec/harness.md §2.1, xtask/src/ci_shard.rs).",
        "# Only the balance of the slices depends on it: every binary is in exactly",
        "# one slice whatever the numbers, and a binary not named here weighs `default`.",
        f"# Measured: GitHub run {run_id} ({runner}, {nproc} vCPUs, {date};",
        "# regenerated with `python3 -I .github/scripts/rebalance-shards.py <dir>`).",
        f"default = {DEFAULT_BINARY_SECONDS:.1f}",
    ]
    if concurrency == 1.0:
        lines.extend([
            f"# Mean slice load divided by {eff_conc:.1f} effective vCPUs exceeds the heaviest",
            "# single item, so slices are load-bound rather than tail-bound; concurrency = 1",
            "# balances total CPU-equivalent load and spreads heavy split tests evenly.",
            "concurrency = 1",
        ])
    else:
        lines.extend([
            f"# A single item dominates a slice's wall time; slices run about {concurrency:.1f} s",
            "# of work per second of wall time so short items pack beside it.",
            f"concurrency = {concurrency:.1f}",
        ])

    lines.extend([
        "",
        "# A step's work outside its test binaries that slice 1 alone runs: the",
        f"# kiln step's clippy ({clippy_wall:.0f} s wall on the runner, scaled by {eff_conc:.1f} effective",
        "# vCPUs to match the CPU-equivalent binary weights). Doc tests run in every",
        "# slice's `cargo test`, so no step has them here.",
        "[fixed]",
        f"kiln = {fixed_kiln:.1f}",
        "",
        "# Binaries whose tests are spread over the slices one by one (each part",
        f"# runs with --exact and its names): calibrated weight >= {SPLIT_THRESHOLD_SECONDS:.0f} s.",
        "[split]",
    ])
    for b in split_bins:
        lines.append(f'"{b}" = true')

    lines.extend([
        "",
        "# Tests of split binaries heavy enough to place by name (libtest's \"has been",
        "# running for over 60 seconds\" in that run); the others share what is left",
        "# of their binary's seconds.",
        "[tests]",
    ])
    for k in sorted(test_weights):
        lines.append(f'"{k}" = {test_weights[k]:.1f}')

    lines.extend(["", "[binaries]"])
    for b in sorted(final_binaries):
        lines.append(f'"{b}" = {final_binaries[b]:.1f}')

    return "\n".join(lines) + "\n"


def main(argv):
    parser = argparse.ArgumentParser(
        description="Regenerate bench/ci-shards.toml from downloaded CI gate artifacts."
    )
    parser.add_argument("artifacts_dir", help="Directory containing gate-* artifacts")
    parser.add_argument(
        "--output",
        "-o",
        help="Write the generated TOML to this path instead of stdout",
    )
    parser.add_argument("--run-id", help="Override GitHub Actions run ID in header")
    parser.add_argument("--date", help="Override measurement date (YYYY-MM-DD) in header")
    parser.add_argument("--runner", default=DEFAULT_RUNNER, help="Runner label in header")
    args = parser.parse_args(argv)

    try:
        data = load_artifacts(args.artifacts_dir)
        text = compute_table(data, run_id=args.run_id, date=args.date, runner=args.runner)
        if args.output:
            out_path = pathlib.Path(args.output)
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_text(text, encoding="utf-8")
        else:
            sys.stdout.write(text)
    except (KeyError, OSError, TypeError, ValueError) as error:
        sys.exit(f"rebalance-shards: {error}")


if __name__ == "__main__":
    main(sys.argv[1:])
