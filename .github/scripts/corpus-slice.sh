#!/usr/bin/env bash
# The LLVM library slice as one job (spec/landed/harness/WP-813.md):
#
#   .github/scripts/corpus-slice.sh [<corpus directory>]
#
# run from the top of a checkout whose `kiln` submodule is there, after the
# setup of .github/actions/slip-ci. It
#   1. builds `cargo xtask`;
#   2. prepares the corpus: `corpus configure llvm`, then `corpus status llvm`,
#      which must say `generated done`. On a finished directory (a cache hit)
#      this looks at the stamps and does nothing;
#   3. runs the migration of target `lib-support-slice` in the judged engine's
#      flags and builds and links its result;
#   4. prints the result line, the patch's size and sha256, the architecture,
#      whether LLVM's configuration found the valgrind header, the closed
#      world, and what each step cost;
#   5. compares with bench/baselines/lib-support-slice.toml.
#
# The corpus directory is the argument, else $SLIP_CORPUS_DIR, else a new
# directory under $RUNNER_TEMP; a relative one is relative to the checkout.
# Jobs: those of a jobserver that MAKEFLAGS already names, else a pool of this
# script's own with $CARGO_BUILD_JOBS jobs, else one per CPU (nproc).
#
# It writes .build/slice-out/ (ignored by git; the job uploads it): run.log,
# prepare.log, status.txt, report.txt, and the kept run's final.patch and
# summary.json. It deletes only an earlier run's final.patch, summary.json and
# report.txt there, and the temporary directory it made. The exit status is 0
# only if the run passed and equals the reference.
set -euo pipefail

out=.build/slice-out
reference=bench/baselines/lib-support-slice.toml
[ -f "$reference" ] || { echo "corpus-slice: no $reference: run this from the top of a checkout" >&2; exit 2; }
mkdir -p "$out"
rm -f "$out/final.patch" "$out/summary.json" "$out/report.txt"

corpus="${1:-${SLIP_CORPUS_DIR:-}}"
[ -n "$corpus" ] || corpus="$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/slip-corpus.XXXXXX")"
mkdir -p "$corpus"
SLIP_CORPUS_DIR="$(cd "$corpus" && pwd)"
export SLIP_CORPUS_DIR
# The front end takes the newest LLVM it finds, and the judge refuses any
# clang but 19.
if [ -z "${KILN_LLVM_DIR:-}" ] && [ -d /usr/lib/llvm-19 ]; then
  export KILN_LLVM_DIR=/usr/lib/llvm-19
fi

scratch="$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/corpus-slice.XXXXXX")"
# The path of the fifo below is one word of MAKEFLAGS: make and xtask split or
# refuse a path with one of these characters.
case "$scratch" in
  *[[:space:]\$\\\'\"\#]*)
    rmdir "$scratch"
    scratch="$(mktemp -d /tmp/corpus-slice.XXXXXX)"
    ;;
esac
sampler=
cleanup() {
  if [ -n "$sampler" ]; then
    kill "$sampler" 2>/dev/null || true
    wait "$sampler" 2>/dev/null || true
  fi
  rm -rf "$scratch"
}
trap cleanup EXIT

# --- Jobs --------------------------------------------------------------------
# `xtask corpus` gives make no -j: without a jobserver the table generators
# compile one file at a time. A pool of N jobs is a fifo with N-1 bytes, since
# every client may run one job without reading it.
case " ${MAKEFLAGS:-} " in
  *" --jobserver-auth="*) echo "corpus-slice: jobs from the caller's jobserver" ;;
  *)
    jobs="${CARGO_BUILD_JOBS:-$(nproc)}"
    case "$jobs" in
      '' | *[!0-9]* | 0) echo "corpus-slice: CARGO_BUILD_JOBS: \`$jobs\` is not a positive integer" >&2; exit 2 ;;
    esac
    mkfifo "$scratch/jobs"
    exec {pool}<>"$scratch/jobs"
    for ((i = 1; i < jobs; i++)); do printf + >&"$pool"; done
    export MAKEFLAGS="-j$jobs --jobserver-auth=fifo:$scratch/jobs"
    echo "corpus-slice: $jobs jobs"
    ;;
esac

# --- Costs -------------------------------------------------------------------
# Used and free KiB of the file systems the job writes to, each counted once.
disk() {
  df -Pk . "$SLIP_CORPUS_DIR" "${CARGO_TARGET_DIR:-.}" 2>/dev/null |
    awk 'NR > 1 && !seen[$6]++ { used += $3; if (free == "" || $4 < free) free = $4 }
         END { print used + 0, free + 0 }'
}
mkdir -p "${CARGO_TARGET_DIR:-.}"
read -r disk_start _ < <(disk)
echo "$disk_start 0" >"$scratch/disk"
sample_disk() {
  local peak="$disk_start" least="" used free
  while :; do
    read -r used free < <(disk)
    if [ "$used" -gt "$peak" ]; then peak="$used"; fi
    if [ -z "$least" ] || [ "$free" -lt "$least" ]; then least="$free"; fi
    echo "$peak $least" >"$scratch/disk.new"
    mv "$scratch/disk.new" "$scratch/disk"
    sleep 5
  done
}
# Its last `sleep` outlives it: without the caller's output, nobody who reads
# that to its end waits for it.
sample_disk >/dev/null 2>&1 &
sampler=$!

# timed STEP LOG COMMAND...: runs COMMAND, shows its output, keeps it in LOG,
# and returns its status. Leaves its costs for the report.
timed() {
  local step="$1" log="$2" start rc=0
  local -a timer=()
  shift 2
  if [ -x /usr/bin/time ]; then
    timer=(/usr/bin/time -f '%U %S %M' -o "$scratch/$step.time")
  fi
  start="$(date +%s.%N)"
  "${timer[@]}" "$@" 2>&1 | tee "$log" || rc="${PIPESTATUS[0]}"
  echo "$start $(date +%s.%N)" >"$scratch/$step.wall"
  return "$rc"
}

# --- The run -----------------------------------------------------------------
timed build "$out/build.log" cargo xtask corpus list
timed prepare "$out/prepare.log" cargo xtask corpus configure llvm
cargo xtask corpus status llvm | tee "$out/status.txt"
if ! grep -q '^generated done' "$out/status.txt"; then
  echo "corpus-slice: the corpus is not ready: \`corpus status llvm\` does not say \`generated done\`" >&2
  exit 1
fi
# A run makes its work directory in the corpus directory if it can. A plain
# file of that name sends it to cargo's target directory, so that a cached
# corpus never holds a run.
[ -e "$SLIP_CORPUS_DIR/llvm/migrate" ] || : >"$SLIP_CORPUS_DIR/llvm/migrate"

run_status=0
timed slice "$out/run.log" cargo xtask corpus target run lib-support-slice \
  --judged-control --judge-rounds 40 --keep --verify-timeout 3600 \
  --history-dir "$PWD/$out/history" || run_status=$?

# --- The report and the comparison -------------------------------------------
verdict=0
python3 -I - "$out" "$reference" "$scratch" "$SLIP_CORPUS_DIR" "$disk_start" "$run_status" <<'PY' || verdict=$?
import hashlib, json, os, platform, re, shutil, sys, tomllib

out, reference, scratch, corpus, disk_start, run_status = sys.argv[1:]
report, problems = [], []


def say(line):
    report.append(line)
    print(line)


def words(path):
    try:
        with open(path, encoding="utf-8") as f:
            return f.read().split()
    except OSError:
        return []


with open(f"{out}/run.log", encoding="utf-8", errors="replace") as f:
    log = f.read().splitlines()

# The last line `target=lib-support-slice <key>=<value>...` is the result; the
# kept directory that holds final.patch is the migration's.
lines = [l for l in log if l.startswith("target=lib-support-slice ")]
line = lines[-1] if lines else ""
fields = dict(w.split("=", 1) for w in line.split() if "=" in w)
kept = [m[1] for m in (re.match(r"kept (/.*)$", l) for l in log) if m]
kept = [d for d in dict.fromkeys(kept) if os.path.isfile(f"{d}/final.patch")]

arch = platform.machine()
config = f"{corpus}/llvm/build/include/llvm/Config/config.h"
with open(config, encoding="utf-8") as f:
    text = f.read()
if re.search(r"^#define HAVE_VALGRIND_VALGRIND_H\b", text, re.M):
    valgrind = "present"
elif re.search(r"#undef HAVE_VALGRIND_VALGRIND_H\b", text):
    valgrind = "absent"
else:
    sys.exit(f"corpus-slice: {config} says nothing about HAVE_VALGRIND_VALGRIND_H")

say("corpus-slice: report")
say(f"result line: {line or '(none)'}")
say(f"architecture: {arch}")
say(f"valgrind header: {valgrind}")
size = digest = None
if len(kept) == 1:
    with open(f"{kept[0]}/final.patch", "rb") as f:
        patch = f.read()
    size, digest = len(patch), hashlib.sha256(patch).hexdigest()
    say(f"patch bytes: {size}")
    say(f"patch sha256: {digest}")
    shutil.copyfile(f"{kept[0]}/final.patch", f"{out}/final.patch")
    try:
        shutil.copyfile(f"{kept[0]}/summary.json", f"{out}/summary.json")
        with open(f"{out}/summary.json", encoding="utf-8") as f:
            world = json.load(f)["assumptions"]
        state = "on" if world["enabled"] else "off"
        left_out = len(world.get("excluded", []))
        say(f"closed world (summary.json): {state}, disabled by {world.get('disabled_by', [])}, {left_out} files excluded")
    except (OSError, ValueError, KeyError, TypeError) as e:
        problems.append(f"the kept run's summary.json cannot be read: {e}")
else:
    problems.append(f"{len(kept)} kept directories hold a final.patch, expected 1")

largest = None
for step, what in (("build", "build of xtask"), ("prepare", "corpus"), ("slice", "slice")):
    wall, cost = words(f"{scratch}/{step}.wall"), words(f"{scratch}/{step}.time")
    elapsed = f"{float(wall[1]) - float(wall[0]):.0f} s" if len(wall) == 2 else "-"
    # GNU time puts a line of text first when the command failed.
    cpu = "-"
    if len(cost) >= 3:
        user, system, rss = cost[-3:]
        cpu = f"{float(user) + float(system):.0f} s"
        largest = max(largest or 0, int(rss))
    say(f"cost of the {what}: elapsed {elapsed}, CPU {cpu}")
peak, free = (int(w) for w in words(f"{scratch}/disk"))
say(f"peak disk use: {(peak - int(disk_start)) / 1048576:.1f} GiB above the start, least free {free / 1048576:.1f} GiB")
say(f"largest resident memory of one process: {'-' if largest is None else f'{largest / 1048576:.1f} GiB'}")
cgroup = words("/sys/fs/cgroup/memory.peak")
if cgroup and cgroup[0].isdigit():
    say(f"peak memory of the container, file cache included: {int(cgroup[0]) / 1073741824:.1f} GiB")

# The verdict of the run itself.
if run_status != "0":
    problems.append(f"the run failed: `corpus target run` exited with status {run_status}")
if not line:
    problems.append("the run printed no result line")
else:
    if fields.get("wrong") != "0":
        problems.append(f"wrong={fields.get('wrong')}, expected wrong=0")
    if fields.get("met") != "true":
        problems.append(f"met={fields.get('met')}, expected met=true")

# The reference: one table per architecture and state of the valgrind header.
with open(reference, "rb") as f:
    entry = tomllib.load(f).get(arch, {}).get(f"valgrind-{valgrind}")
if entry is None:
    problems.append(f"no reference for {arch}, valgrind header {valgrind}: measured {digest} ({size} bytes)")
else:
    if set(entry) != {"result", "patch_bytes", "patch_sha256"}:
        sys.exit(f"corpus-slice: {reference}: [{arch}.valgrind-{valgrind}] needs exactly result, patch_bytes, patch_sha256")
    for word in entry["result"].split():
        key, _, want = word.partition("=")
        if fields.get(key) != want:
            found = f"{key}={fields[key]}" if key in fields else f"no {key}"
            problems.append(f"result line differs: expected {word}, found {found}")
    if size != entry["patch_bytes"]:
        problems.append(f"patch bytes differ: expected {entry['patch_bytes']}, found {size}")
    if digest != entry["patch_sha256"]:
        problems.append(f"patch sha256 differs: expected {entry['patch_sha256']}, found {digest}")

for p in problems:
    say(f"corpus-slice: FAILED: {p}")
if not problems:
    say(f"corpus-slice: ok: equal to the reference for {arch}, valgrind header {valgrind}")
with open(f"{out}/report.txt", "w", encoding="utf-8") as f:
    f.write("\n".join(report) + "\n")
sys.exit(1 if problems else 0)
PY
exit "$verdict"
