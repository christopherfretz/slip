#!/usr/bin/env bash
# One slice of the gate on a hosted runner (.github/workflows/ci.yml,
# spec/harness.md §2.1 "CI"):
#
#   .github/scripts/gate-slice.sh <job> <cargo xtask ci arguments>...
#
# runs `cargo xtask ci <arguments>` and writes, whatever its verdict, into
# .build/ci-out/ (ignored by git; the job uploads it):
#   gate.log          the gate's output, also shown in the job log;
#   record.json       the job, its arguments, the exit status, the job's
#                     wall time, each step's wall time (from the gate's
#                     `<step>: ok (<s>s...)` lines; null for a step that
#                     failed), and the peak memory: the container cgroup's
#                     memory.peak (page cache included, so it reaches the
#                     container's limit on a long job), its oom_kill count
#                     and /usr/bin/time's largest process, and the CPU
#                     seconds (user + system) of the gate and what it waited
#                     for, plus a diagnostic host fingerprint;
#   slip-ci-times.json  the test runner's per-binary seconds, when written;
#   accounting/       the `test` and `kiln` steps' accounting files
#                     (`--accounting`, which this script adds); `check`
#                     reads them (.github/scripts/check-accounting.py).
# The exit status is the gate's. A `ci: note: not in the gate environment`
# line (a SLIP_* or KILN_* variable the workflow leaked) fails the job.
# `check` reads every job's record.json (.github/scripts/check-records.py):
# a job that wrote none, or one without a passing time for each of its
# steps, fails it. Without /usr/bin/time (not on a runner, where the
# workflow installs it) the cost fields are null; no verdict reads them.
set -euo pipefail
job="$1"
shift
# Required test compilers enforced on the `test` and `kiln` slices (one list,
# appended to SLIP_CI_REQUIRE_NO_SKIPS so a missing compiler fails the hosted
# gate instead of skipping silently while local runs without them still pass).
REQUIRED_TEST_COMPILERS=(g++-13 g++-14 clang++-19)
for arg in "$@"; do
  if [ "$arg" = "test" ] || [ "$arg" = "kiln" ]; then
    for compiler in "${REQUIRED_TEST_COMPILERS[@]}"; do
      SLIP_CI_REQUIRE_NO_SKIPS="${SLIP_CI_REQUIRE_NO_SKIPS:+${SLIP_CI_REQUIRE_NO_SKIPS}; }missing compiler ${compiler}"
    done
    export SLIP_CI_REQUIRE_NO_SKIPS
    break
  fi
done
out=.build/ci-out
mkdir -p "$out"
start="$(date +%s.%N)"
timer=()
if [ -x /usr/bin/time ]; then
  timer=(/usr/bin/time -v -o "$out/time.txt")
fi
set +e
"${timer[@]}" cargo xtask ci --accounting "$out/accounting" "$@" 2>&1 | tee "$out/gate.log"
status="${PIPESTATUS[0]}"
set -e
end="$(date +%s.%N)"
peak="$(cat /sys/fs/cgroup/memory.peak 2>/dev/null || true)"
ooms="$(awk '$1 == "oom_kill" { print $2 }' /sys/fs/cgroup/memory.events 2>/dev/null || true)"
if [ -f target/slip-ci-times.json ]; then
  cp target/slip-ci-times.json "$out/"
fi
python3 -I - "$job" "$status" "$start" "$end" "${peak:-}" "${ooms:-}" "$out" "$@" <<'PY'
import json, os, re, subprocess, sys
from pathlib import Path
job, status, start, end, peak, ooms, out, *args = sys.argv[1:]
steps = {}
for line in open(f"{out}/gate.log", encoding="utf-8", errors="replace"):
    m = re.match(r"^([a-z-]+): ok \(([0-9.]+)s", line)
    if m:
        steps[m.group(1)] = float(m.group(2))
        continue
    m = re.match(r"^([a-z-]+): FAILED$", line.rstrip("\n"))
    if m:
        steps[m.group(1)] = None
max_rss_kb = None
cpu = {}
try:
    for line in open(f"{out}/time.txt", encoding="utf-8"):
        if "Maximum resident set size" in line:
            max_rss_kb = int(line.rsplit(":", 1)[1])
        elif line.strip().startswith(("User time (seconds)", "System time (seconds)")):
            cpu[line.split("(")[0].strip()] = float(line.rsplit(":", 1)[1])
except OSError:
    pass
# Runner hardware can legitimately differ between slices.
wanted = {"model name": "cpu_model", "CPU part": "cpu_part", "CPU implementer": "cpu_implementer"}
cpu_info = {key: set() for key in wanted.values()}
try:
    for line in Path("/proc/cpuinfo").read_text(encoding="utf-8", errors="replace").splitlines():
        key, sep, value = line.partition(":")
        field = wanted.get(key.strip())
        if sep and field and value.strip():
            cpu_info[field].add(value.strip())
except OSError:
    pass
try:
    nproc = int(subprocess.check_output(["nproc"], text=True).strip())
except (OSError, subprocess.CalledProcessError, ValueError):
    nproc = None
host = {key: sorted(values) for key, values in cpu_info.items()}
host["nproc"] = nproc
host["region"] = os.environ.get("RUNNER_REGION") or os.environ.get("AZURE_REGION") or None
record = {
    "job": job,
    "host": host,
    "args": args,
    "exit_status": int(status),
    "wall_seconds": round(float(end) - float(start), 1),
    "steps": steps,
    "cgroup_memory_peak_bytes": int(peak) if peak.isdigit() else None,
    "cgroup_oom_kills": int(ooms) if ooms.isdigit() else None,
    "max_process_rss_kb": max_rss_kb,
    "cpu_seconds": round(sum(cpu.values()), 1) if len(cpu) == 2 else None,
}
with open(f"{out}/record.json", "w", encoding="utf-8") as f:
    json.dump(record, f, indent=2)
    f.write("\n")
print(json.dumps(record))
PY
if grep -q '^ci: note: not in the gate environment' "$out/gate.log"; then
  echo "gate-slice: the workflow leaks SLIP_*/KILN_* variables into the gate's caller" >&2
  exit 1
fi
exit "$status"
