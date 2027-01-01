# What to collect from a long run after its first verify

For a `migrate run` (see [up-front.md](up-front.md)) that is still going, or was stopped, after its **first
verify step** ended. Everything here **reads** the run's output folder. Nothing writes into it, and the run
need not be stopped. It takes a few minutes, and step 2 takes longer on a large store.

The commands were written from the tool's code. They were **not run on a store made by an older revision**.
If one prints nothing, or an error, send the error text (identifiers and paths replaced) and go on with the
next step: each step stands alone.

Send back **only what the steps print**: whole numbers, Slip's own words, times of day. No path, no name, no
source text. Where a step could print more than that, it says so.

## Names

```bash
OUT=...        # the run's output folder (the one given to --store, --rounds-dir)
S=...          # the slip binary THAT RUN uses (not a newer build: it reads that run's files)
KIT=...        # the newest checkout of this branch, for counts.py only: git pull --ff-only
W=$(mktemp -d) # scratch, outside OUT
```

## 1. Is the first verify complete, and has a second one begun?

```bash
ls "$OUT"/store/shards/*/ | grep -c '^verify\.'      # 1 = one judgment so far; 2 or more = a later one began
V=$(ls "$OUT"/store/shards/*/ | sed -n 's/^verify\.\([0-9]*\)$/\1/p' | sort -n | head -1); echo "$V"
ls "$OUT"/store/shards/*/verify."$V"/ | wc -l        # readers verified in the first judgment
sleep 300; ls "$OUT"/store/shards/*/verify."$V"/ | wc -l
```

Send the four numbers and the number of commands in the database. The first verify is complete when the
last two numbers are equal and near the number of commands (a reader that failed twice has no file).

## 2. The first judgment: readers by verdict and refusals by cause

**From v0.18 on, and for every run with `--outcome-digest only`, read the judgment's own list first.** The
run writes one after every judgment, before it goes on: `conflicts.judgment-<k>.json` and `.txt` in the
folder given to `--rounds-dir`. It is complete in its items (every refused reader of that image, each cause
once, with its readers), and it is what the digest decided:

```bash
ls "$OUT"/rounds/conflicts.judgment-*.json                 # the folder given to --rounds-dir
python3 "$KIT/onboarding/counts.py" --conflicts "$OUT/rounds/conflicts.judgment-1.json"
```

Send the whole output. `conflicts readers accepted` is the number of readers that the judgment accepted;
`conflicts digest_reason …` and `conflicts gap_of_the_tool …` are the causes by the tool's own words. The
text file's first line says `the list of judgment <k>, after which the search went on`. Against the final
list it lacks only the reason of the stop and the files `steps.proposed` and `steps.next`.

**The command below counts verify's RECORDS.** Under `--outcome-digest only` the records do not decide:
a reader that the records refuse and the digest accepts is accepted. So below, `accepted` is too small
and the refusals are not the run's. Run it only for a run without the digest, or when asked for the
records' view, and say which it is.

`counts.py` finds the judgments through a file that the run may write only later. Give it one that names
the first verify:

```bash
mkdir "$W/rounds"
printf '{"verify_round": %s}\n' "$V" > "$W/rounds/site-ladders-1.json"
python3 "$KIT/onboarding/counts.py" --rounds-dir "$W/rounds" --store "$OUT/store" --slip "$S" > "$W/judgment.txt"
cat "$W/judgment.txt"
```

It starts `$S dump` once for each reader, so it takes some minutes. Send the whole output. If it prints
`counts.py: slip` or `counts.py: store`, send that word, and instead send this for **one** file of the
verify folder: the names of its sections and the fields of its verdict (field names only):

```bash
F=$(ls "$OUT"/store/shards/*/verify."$V"/* | head -1)
SLIP_HARNESS=1 "$S" dump "$F" | python3 -c 'import json,sys; s=json.load(sys.stdin)["sections"]; print(sorted(s)); print(sorted((s.get("verdict") or {}).keys())); print(sorted((s.get("outcome") or {}).keys()))'
```

## 3. Which steps ran, in order, and when each started

```bash
ls "$OUT"/store/runs/*/ | sed -n 's/^\([a-z_]*\)\.\([0-9]*\)\.\([0-9]*\)\.run$/\3 \1 \2/p' | sort -n \
  | awk '{ printf "%s %s %s\n", strftime("%m-%d %H:%M", int($1 / 1000000000)), $2, $3 }'
```

Each line is a start time (GNU awk; local time), the step's kind and its number (small numbers are plan and
verify rounds, the very large ones are placement steps and the plain map). Send all lines as they are. They show which rule made the run plan
more than once, and how long the run spent between its last plan and the verify.

## 4. How many names each further plan round made stay

```bash
for n in 1 2 3 4; do
  a="$OUT/store/stay-explain.$n"; b="$OUT/store/stay-explain.$((n + 1))"
  [ -f "$a" ] && [ -f "$b" ] || continue
  for rule in S6 ALL; do
    awk -F'\t' -v r="$rule" 'r == "ALL" || $1 == r { print $4 }' "$a" | sort -u > "$W/a"
    awk -F'\t' -v r="$rule" 'r == "ALL" || $1 == r { print $4 }' "$b" | sort -u > "$W/b"
    echo "round $n to $((n + 1)), $rule: before $(wc -l < "$W/a"), after $(wc -l < "$W/b"), new $(comm -13 "$W/a" "$W/b" | wc -l)"
  done
done
awk -F'\t' '{ print $1 }' "$OUT"/store/stay-explain.1 | sort | uniq -c
```

Send the lines. (The files themselves hold names: do not send them.) The last command prints a count for each
rule word of the tool.

## 5. How many units' plans changed between plan 1 and plan 2 (a sample of 300)

```bash
P=$(ls -d "$OUT"/store/shards/*/map.1 | head -1); Q=${P%map.1}map.2
n=0; d=0
for f in $(ls "$P" | awk 'NR % 25 == 1' | head -300); do
  [ -f "$Q/$f" ] || continue
  n=$((n + 1))
  SLIP_HARNESS=1 "$S" dump "$P/$f" | python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin)["sections"].get("edits"), sort_keys=True))' > "$W/e1"
  SLIP_HARNESS=1 "$S" dump "$Q/$f" | python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin)["sections"].get("edits"), sort_keys=True))' > "$W/e2"
  cmp -s "$W/e1" "$W/e2" || d=$((d + 1))
done
echo "plans compared $n, different $d"
```

Send the one line. If the folders `map.1` and `map.2` are not there, send the output of
`ls "$OUT"/store/shards/*/ | sed 's/\.[0-9]*$//' | sort | uniq -c` (folder kinds and how many of each).

## 6. Memory and age of the run's processes

```bash
for p in $(pgrep -x slip); do
  printf '%s kB peak, %s kB now, running %s\n' \
    "$(awk '/VmHWM/ { print $2 }' /proc/$p/status)" "$(awk '/VmRSS/ { print $2 }' /proc/$p/status)" \
    "$(ps -o etime= -p $p | tr -d ' ')"
done | sort -n | tail -3
```

Send the three lines (the largest three processes; the last is normally the run itself). If the binary has
another name, use that name.

## 7. Each finished step: its time, its width, and how often a unit was started again

A step's record is written when the step ends. Workers are admitted by memory (`--memory` is a budget for all
workers together): a worker killed because the workers together passed the budget is started again, and a unit
that was killed three times, or passed the per-unit cap, runs **alone** while every other unit waits. That is
why a step is sometimes wide and sometimes one process. This step counts it.

```bash
cat > "$W/runs.py" <<'PY'
import collections, json, sys
s = json.load(sys.stdin).get("sections", {})
run, jobs = s.get("run", {}), s.get("jobs", [])
ends = collections.Counter(str(j.get("end")) for j in jobs)
tries = collections.Counter()
for j in jobs:
    tries[j.get("observer")] += 1
again = sum(1 for n in tries.values() if n > 1)
lost = sum(int(j.get("wall_ns", 0)) for j in jobs if not str(j.get("end")).lower().startswith("complet"))
peaks = sorted((int(j.get("peak_rss", 0)) for j in jobs), reverse=True)
gib = lambda n: round(int(n) / 2**30, 1)
print(run.get("phase"), run.get("round"), "minutes", round(int(run.get("wall_ns", 0)) / 6e10),
      "cores", run.get("cores"), "workers_max", run.get("workers_max"),
      "budget_gib", gib(run.get("memory_budget", 0)), "peak_sum_gib", gib(run.get("peak_rss_sum", 0)),
      "units", len(tries), "starts", len(jobs), "units_started_again", again,
      "most_starts", max(tries.values() or [0]), "worker_minutes_not_completed", round(lost / 6e10),
      "largest_gib", [gib(n) for n in peaks[:5]], "ends", dict(ends))
PY
for r in "$OUT"/store/runs/*/*.run; do SLIP_HARNESS=1 "$S" dump "$r" | python3 "$W/runs.py"; done
```

One line for each finished step: send them all. Every word is a field or a value of the tool's own record.
The budget counts the workers only, not the run's own process (step 6 has that one's size).

## 8. If the run ended by itself

Then it wrote its list. Send what `up-front.md` asks for under "What to send back": the output of
`counts.py` on the summary, the list and the run's times.

## What a stopped run leaves (v0.18 on)

A run that is stopped (SIGTERM; never SIGKILL the top process) writes no final list and no steps files.
What it leaves in the folder of `--rounds-dir` is the list of each judgment that ended:
`conflicts.judgment-<k>.json`. **Keep the highest one and the ones below it**: the highest can be of a trial
image that the search then threw away. A run stopped inside its first judgment leaves no list. A run that
starts with the same folder removes them: copy them out before the next run.

From v0.18 a run seldom needs to be stopped: when a round of steps makes readers worse, the run ends by
itself with its list (`judged_control stop readers_worse`), where an older version built one whole image
for each step of the round. After a judgment the log says what the search does: `projection <k> of <n>`
is one image of such a series, and `readers worse: …` is the line of the end.

## When to stop a run of an older revision

After its first judgment a run may judge again (it tries other spellings for refused places, and may plan
again). The number of further judgments is bounded by `--judge-rounds` (40 if not given), and each is a
whole verify with the steps before it. If step 1 shows that a second verify began, and a newer revision of
the tool is out or due, take the numbers of steps 1 to 7 and stop the run: the first judgment holds nearly
all of what such a run tells.
