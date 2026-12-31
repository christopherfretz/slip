# First look: does Slip read this code base?

Slip moves declarations from one C++ root namespace to another. This procedure
checks whether Slip reads one component, what prevents a move and when the
build compiler confirms equal code. It **does not change any source file**.
Parts A and B give a first reading. Part C lets the search continue to its
budget on a fresh run.

Status: v0.7. Rehearsed on Debian 13 with GCC 13 at `-std=gnu++17` on an open-source C++ project. Untested on
other distributions. If a command here is refused as written, that is a result: report the first error line
and stop that part.

## Rules (they outrank every step)

1. **Read-only.** No step may modify the code base. Slip writes only into the directories you give it
   (`--store`, `OUT`). Work on a clean checkout; run `git status --short` in it before and after and report
   that it is unchanged. Never apply the patch Slip may write.
2. **If the code base is not public, nothing identifying goes into the report.** The report may contain:
   numbers; Slip's own words (statuses, reasons, option names); compiler and library versions; the C++
   standard; error texts **with every identifier, path, namespace, macro and string of the code base
   replaced** (`A`, `B`, `ns1`, `file1.h`). No file names, no namespaces, no type or function names, no source
   lines, no directory layout.
3. **Report problems as observed.** Do not patch Slip, its front end (`kiln/`, a submodule) or
   the code base to get further, except where a step says so.
4. If a step runs longer than three times its estimate scaled for the number of units and CPUs,
   or a worker process passes about 2 GB, stop it with SIGTERM (never SIGKILL the top `slip` process: its
   workers must end with it) and report how far it got.

## Decide first

- **The component**: an application or top-level library **with its tests** that nothing outside it includes,
  about 30 to 300 compile commands, building with GCC 13 at `-std=gnu++17`. (Other compilers and standards
  work; this is the configuration the procedure was rehearsed with.)
- **The namespaces**: the root namespace to move from (`OLD`) and the one to move to (`NEW`), written as in
  code, without `::`. `NEW` may already exist and be full.
- **The owned paths**: every directory of the checkout that Slip may edit. That is the component's sources,
  its tests and its generated sources. Everything else is read-only.

## Step 0: build the component normally

Configure and build the component as usual, so that every generated header exists, with
`CMAKE_EXPORT_COMPILE_COMMANDS=ON` (or the build system's equivalent). You need a `compile_commands.json`
that holds **only the component's commands** (its sources and its tests). If the build tree's database holds
more, filter it by the component's directories.

## Step 1: build Slip

If you already have this branch, follow the [update steps](README.md#updates)
before using the new tool. For a new checkout, follow the steps below.

The prerequisites are a Rust toolchain (the version is pinned by `rust-toolchain.toml`), a C compiler and
linker for it, and about 3 GB of disk for the checkout and the build (the release build alone took 1.5 GB).
`--single-branch` matters: this branch is about 55 MB, and without the option git fetches every branch of the
repository, over 2 GB of archived run results that the procedure does not use. The front end is a Rust library
in the submodule `kiln/`; the same `cargo` command builds it from source. The
stores of the runs need the room that "Time and memory" below gives.

```
git clone --single-branch --recurse-submodules -b probes/onboarding https://github.com/christopherfretz/slip.git
cd slip
cargo build --release -p slip_cli --bin slip
./target/release/slip --version
git rev-parse HEAD
```

Below, `S` is the absolute path of `target/release/slip` and `K` the absolute path of this `onboarding`
folder. Set both in the shell that runs the later steps:

```
S=$PWD/target/release/slip
K=$PWD/onboarding
```

Run the remaining steps in a fresh scratch folder outside the source
checkout. Use the full path to the original `compile_commands.json` in
both `mkdb.py` commands. The generated database and logs stay in scratch.

Report: did it build; the `--version` line; the commit; if it did not build, the first error.

## Step 2: a copy of the database that names the compiler's own folder

On a machine with more than one GCC the front end may otherwise read another libstdc++ than the compiler
does.

```
python3 "$K/mkdb.py" /path/to/compile_commands.json db.json /path/to/the/g++
```

Use the original build database and the `g++` that the commands use. It keeps the C++ entries and prints counts.

Two options are for later, when a step asks for them; repeat them each time you make a copy:
`--drop=-fsome-option` leaves a compiler option out of every command, and `--std=gnu++17` changes the
standard. Python 3.6 or later runs every script of this folder, with no package.

Report: the line it prints. Check its "not C++" count against what you expect: an entry whose compiler word
is not recognized as `g++` / `c++` (with a prefix or a version suffix, or behind `ccache`) is left out too.

## Step 3: which library does the front end read (once)

```
python3 $K/mkwhich.py db.json $K/which.cpp which.json
$S parse --db which.json --store /scratch/slip-st0 -j 1
```

It must fail, with an error that names `front_end_reads<13, <a date>>` when the compiler is GCC 13: the first
number is the major version of the libstdc++ that the front end read. Report the two numbers. If the first is
not the compiler's major version, stop and report: every later figure would be about the wrong library.

## Part A: the parse census

```
$S parse --db db.json --store /scratch/slip-st-a --limit 50 -j 8 > parse50.out 2> parse50.err   # a trial
$S parse --db db.json --store /scratch/slip-st-a -j 8 > parse.out 2> parse.err                  # everything
```

`-j` is the number of worker processes; start with 8 and report the memory you saw. Look at the trial before
you start the whole census: one cause for most of the refusals is nearly always the set-up (a generated header
that is not built, a wrong GCC folder).

The exit status: 0, every unit is `ok`. 1, some are not: a result, not a failure. 2, the command line is wrong.
3, something cannot be read, and the one line on standard error says what (`the store is busy`: another `slip`
uses it).

`parse.out` ends with count lines: `plan`, `observers`, `excluded <reason> <n>`, `selected`,
`shard <status> <n>`, `job <end> <n>`, `wall`, `peak_rss <bytes> <file>`, `run <path>`. `parse.err` has one
line for each unit that is not `ok`: `slip: <status>: <main file>: <first line of the message>`. The statuses:
`diagnosed`, the front end finds an error in the code; `rejected`, it does not take the command; `failed`,
time, memory or a crash.

An excluded command has no line in `parse.err`. If a reason but `not_a_compile` is not 0, this lists the
commands, and for `unsupported_flag` the option that the front end does not know. Its output holds paths:

```
$S dump /scratch/slip-st-a/plans/* | python3 -c '
import json, sys
for x in json.load(sys.stdin)["sections"]["excluded"]:
    print(x["reason"], x["detail"], x["file"])' | sort | head -50
```

(If the store holds more than one plan, name the one of the `plan` line of `parse.out`.)

Report for Part A:
- the output of the counting script. It prints counts and no path or name (see "The counts" below):

  ```
  python3 $K/counts.py --parse-out parse.out --parse-err parse.err
  ```

- the script groups the refused units by a rough class of their first error. Where a class is large, or is
  `other`: the units by KIND of first error, with a count per kind and the error text with
  identifiers replaced. Group by the shape of the message, for example: "unknown option `-fX`" (option names
  are fine to report), "file not found" (say whether it is a generated header, a system header or a project
  header, not its name), "no member named A in B", "call is ambiguous", "static assertion failed", a crash or
  a timeout;
- for the **three most frequent kinds**, if you can: a minimized, standalone C++ file (identifiers renamed,
  nothing of the code base left) that shows the same error with the same compiler flags, plus those flags
  without paths (`g++ -std=gnu++17 -O2 -DNDEBUG ...`). Check that the compiler itself accepts the file. This
  is the most useful part of the report: each such file becomes a fix in the front end;
- wall time and peak memory, if they are far from "Time and memory" below.

If more than a quarter of the units are refused, stop after Part A.

## Between A and B: a database without the refused units

One unit that the census refuses stops the whole run of Part B (`stop_reason` `fold_error`, nothing planned).
So Part B gets a database without the files named in `parse.err`:

```
python3 "$K/mkdb.py" /path/to/compile_commands.json db-b.json /path/to/the/g++ parse.err
```

If every command passed and you have no error file, omit the final
`parse.err` argument. Use the same build compiler as in Step 2.

Check that the "named in the error file" count it prints equals the number of refused units of Part A. If it
is lower, the paths did not match: report that and remove the entries by hand.

## Part B: two judgments

Use Bash 4 or later for the commands below. Run them in the folder that
holds `db-b.json`. Slip now runs the build's compiler to compare emitted
code for the original and proposed source. Use a trusted database and
compiler. The scratch filesystem must permit execution.

### Match the compiler spellings

List the compiler words **locally**. The left side of each mapping must
match the database exactly, including a version suffix or relative path.
Run `<compiler> --version` for each spelling in the database, and if a
bare name resolves to another version, make the database name the
build's own compiler by its versioned spelling (for example, `g++-13`
when `g++` finds GCC 14).

```bash
python3 -c 'import json; print("\n".join(sorted({e["arguments"][0] for e in json.load(open("db-b.json"))})))'
```

`mkdb.py` adds `--gcc-install-dir=...` for Slip's front end. GCC itself
rejects that option. The wrapper removes just that argument when Slip
invokes GCC, including during the comparison. It reads the real compiler
path from a sibling file because the comparison clears the caller's
environment. If a spelling names a launcher that needs its environment,
put the absolute path of the real compiler binary in the sibling file.
Check each database spelling and its wrapper with `--version` before
starting. Keep the wrapper, that file and the compiler fixed for the run.

Set these values for your build. Use absolute paths for `ROOT`, `OUT` and
the real compiler. Choose a new `OUT` outside the checkout.

```bash
ROOT=/path/to/checkout
OUT=/scratch/slip-b
OLD=old_namespace
NEW=new_namespace
JOBS=4
mkdir "$OUT"
cp "$K/gxx-wrapper.sh" "$OUT/gxx-1"
chmod +x "$OUT/gxx-1"
printf '%s\n' /absolute/path/to/g++-13 > "$OUT/gxx-1.compiler"
"$OUT/gxx-1" --version
compilers=(--compiler "g++-13=$OUT/gxx-1")
```

Replace `g++-13` to the left of `=` with the word printed above. For
each additional spelling append a pair, for example
`compilers+=(--compiler "/another/spelling/g++-13=$OUT/gxx-1")`.
Only reuse a wrapper for spellings of the same compiler. For another
executable make a second copy and sibling file with a new number.
If the commands use different GCC installations, first make separate
database copies for each installation with the matching `mkdb.py`
argument and combine their JSON arrays. Check each wrapper's version
against the compiler that built the component.

### Select the owned files and run

Give the component's sources, tests and generated files. For each
directory include the matching `--unobserved` option. For an exact list
of individual files use one `--owned` per file and omit `--unobserved`
for those files. Replace the example array with your own.

```bash
ownership=(--owned "$ROOT/component" --unobserved "$ROOT/component")
ownership+=(--owned "$ROOT/tests" --unobserved "$ROOT/tests")
```

* Set `SLIP_HARNESS=1` to enable the migration command.
* `SLIP_TRIAL_REACH_HOLDS` is no longer read (since v0.15): leave it unset. Slip does not look for stays by itself; what stays is declared in the steps file of `up-front.md`.
* Leave `SLIP_REQUAL_CENSUS` unset. Setting it to `1` records extra spelling-refusal statistics without changing decisions.
* Leave `SLIP_MUT_ADL` unset. This revision does not read the old `none` setting for argument-dependent lookup.

```bash
export SLIP_HARNESS=1
unset SLIP_REQUAL_CENSUS SLIP_MUT_ADL SLIP_TRIAL_REACH_HOLDS
"$S" migrate run --db db-b.json --from "$OLD" --to "$NEW" \
  --closed-world --placement-assumptions --judged-control --judge-rounds 2 --max-rounds 12 \
  "${compilers[@]}" --relative-to "$ROOT" "${ownership[@]}" --unlisted-readonly \
  --store "$OUT/store" --patch "$OUT/final.patch" --vfs "$OUT/vfs.json" --declared "$OUT/declared" \
  --rounds-dir "$OUT/rounds" --summary "$OUT/summary.json" -j "$JOBS" --memory 9G > "$OUT/migrate.log" 2>&1
echo "exit $?"
```

`--closed-world` assumes the database covers every build in scope.
Run this procedure only if that is appropriate. A database reduced
after Part A covers only the retained commands. A two-judgment run can
end with exit status 1, `conflicts` and no patch. In the summary,
`judged_control.stop` is then `budget_exhausted`: the search used both
judgments. It gives no final migration count.

- Own the code that uses `OLD`, including tests. A read-only user can keep a declaration in place (`S1:dependency`).
- `--unobserved` allows files under the named directory that no retained command reads. Without it they can stop the run with `closure_gap`. It does not prove anything about those files.
- `--unlisted-readonly` keeps other paths read-only. If a directory within an owned tree must stay read-only, list the narrower owned paths instead.
- Keep `final.patch` local. The command writes proposed edits to that file and leaves the checkout untouched.

### Reading the result

**Progress.** Since v0.14 the run says each step as it goes: lines
`slip: [<step>] …` in `migrate.log`, and the same with the time of day
in `$OUT/rounds/run.log` (it holds paths and names: keep it local). The
other lines in `migrate.log` appear when the run ends. From a second
shell with the same `OUT` you can also list completed phase records and
judgments in time order. Check the final summary for publication.

```bash
ls -lt "$OUT"/store/runs/*/*.run
ls -lt "$OUT"/rounds/site-ladders-*.json
```

**Symbol counts.** These fields under `emitted_readers` describe how
Slip compared symbols. None requires action.

- `proposed_without_row.readers` counts compared readers for which Slip
  proposed GCC symbol names without a matching entry in the front end's
  list. `not_asked` counts class symbols such as vtables for which Slip
  skips the list. `not_listed` counts the other proposals without an entry.
- `paired_by_order.pairs` counts pairs matched by order of appearance
  when the front end supplied no name. It covers the last judged image,
  including pairs in refused readers. `paired_by_order.refused` counts refusals for
  symbols without a name by reason across **all** images, once per reader per image.
- `paired_by_order.named_not_in_text` counts functions and variables for
  which none of the names recorded for the source appears in its
  assembly. This includes functions for which the compiler emitted nothing.

**Which readers reach the compiler?** For readers of changed files, Slip
asks for a comparison when verify accepts the reader or leaves only
eligible undecided rows, such as rows equal on both sides.
`not_accepted_by_verify` counts readers that fail this check.
In v0.6 a refusal for `#include MACRO` in a read-only header prevented
comparison. In a closed world v0.7 checks what the operand read and can
treat it like a written header name when the recorded definitions come
from the library and owned code cannot influence the choice.

**Changed strings.** Even with otherwise identical code, a changed
string constant gives `a changed text is not accepted yet`, for example
when a macro prints its argument or `__PRETTY_FUNCTION__` includes a
renamed type. With more judgments Slip can keep the affected declaration
in place and publish the rest, though it may have to keep more.
A later kit is planned to accept changes proved to come from printed
macro arguments. If verify already accepts the reader,
`--publish-unconfirmed=<file>` explicitly allows publication despite
that reader's compiler refusal (use the observer ID for an ambiguous
file, expect `NOT CONFIRMED` and exit 5).

`summary.json` reports the judged image. If no image was published,
`emitted_readers` can still describe the last comparison. Read the
following evidence separately.

| Question | What to look for locally |
|---|---|
| How many readers needed equal compiled code to pass? | `accepted by the compiled comparison` in the log or `emitted_readers.decided_by_compiler`. A reader can also have equal code when records already suffice. |
| What did the compiler comparison say? | In `emitted`, `result` is `equal` or `refused` for a comparison. A refusal includes a private `reason`, such as `the compiler emits something else` or `a string constant changed`. The log's `not confirmed` lines can refer to earlier images. The overall `refused` count includes other reasons too. |
| What did it skip? | `compared what is emitted` splits out readers with no changed input, ones verify did not accept and ones `not compiled`. The last group is also reported by `NOT COMPILED` and `emitted_readers.not_compiled`. |

The log groups readers that the records accept despite an undecided row
with the other readers accepted by records. In the summary that group
is `accepted_undecided` minus `decided_by_compiler`. If `emitted` is
null, check `unconfirmed[].now`. A value of `refused` means a compiler
refusal in the last judged image. An `undecided` row still lacks enough
evidence. Do not infer compiler refusals from the total refusals.

If the build's compiler is unavailable, first find the matching executable
and supply its mapping. Only give `--allow-not-compiled=<exact spelling>`
if you explicitly accept a result without that compiler's check. It can
also permit a substitute compiler, reported as `COMPILED BY ANOTHER`.
Do not use it for this rehearsal or to hide an invalid flag. Equal code
covers only what the selected commands actually compile.

Report the exit status, whether the checkout stayed unchanged and the
following counts. Keep all files local. If no judgment finished, omit
the last three options. If there is no summary, report the stop and
the number of complete `site-ladders-*.json` files under `$OUT/rounds`.

```bash
python3 "$K/counts.py" --summary "$OUT/summary.json" --rounds-dir "$OUT/rounds" --store "$OUT/store" --slip "$S"
if test -f "$OUT/final.patch"; then wc -l < "$OUT/final.patch"; fi
```

## Part C: run to the end

If Part B worked, repeat its setup with a **new** `OUT`, including the
wrapper files and mappings. Repeat the same migration command with
`--judge-rounds 40` in place of `--judge-rounds 2`. This gives the
controller time to try more plans. It can still exhaust the budget.
A full run of this unlanded, partly unreviewed proof tool on an
open-source C++ project with 104 commands took 5,090 seconds wall time
with four workers. That run used project-specific settings. Use its
time only as a sizing example.

To stop either run, send SIGTERM to the top-level Slip process from
another shell (`kill -TERM PID`). Let it and its workers exit. Leave
the store, log and completed judgment files in place. A stopped run
can lack a summary or patch. Do not treat partial files as a published
change. Use a fresh output directory for a later run. Report **counts
only**, using the Part B counting command when the files exist.
Keep the output local until the report is answered.

## The counts

`counts.py` prints one whole number on each line, behind words that stand in the script itself. A word of your
files is printed only if it is in the script's list for that field, and anything else is counted as `other`. So
no path, no name and no source text comes out, and an error prints a fixed line. `python3 $K/counts_test.py`
checks this. Read the output before you send it all the same, and send no other file: `parse.err`,
`migrate.log`, `summary.json` and the stores hold paths, names and source text.

| Begins with | Is |
|---|---|
| `command` | commands of the database: listed, excluded by reason, taken. `listed` is taken plus excluded: an entry that repeats another is in neither |
| `shard`, `job` | units by result; how the worker processes ended |
| `refused_unit` | units that are not `ok`, by status and class of the first error |
| `census wall_ms`, `census peak_rss_mib` | time of the census, and memory of its largest worker |
| `run_stop`, `run rounds` | why the run ended, and the rounds of its summary. The plans that the judge makes anew inside a round are not counted here |
| `plan_1` | the first round of the summary AS THE JUDGE LEFT IT: entities that move and that stay, by rule; places that were not written, by reason. `movers 0` here does not say that the first plan moved nothing |
| `first_plan sites` | the places of the plan that the judge began with: `proposed`, an edit was proposed there; `unedited`, none was |
| `census` with `movers`, `stayers`, `by_rule`, `by_class` | the same as `plan_1` for the end of the run. A class `hold:<word>` is an entity that the judge kept back, with its reason; `hold:tie:<word>` one that stays with such an entity; `spell_rejected:<words>` a place whose new spelling was refused, with the codes of the refusal |
| `by_rule -:abandoned` | what the run left where it is because its judgments were used up. With `--judge-rounds 2` this is normally every entity, with `movers 0`, `run_stop conflicts` and `budget_exhausted` in the line `judged_control`: no refusal, and nothing about how much can move |
| `judged_control` | why the judge stopped, its judgments, and what it kept back, by reason |
| `phase` | time and memory of each part of the run |
| `judgment_1`, `judgment_2` | verification outcomes before compiler comparison, by rule, cause and kind |
| `emitted_readers` | `accepted` is `decided_by_records` plus `accepted_undecided`. The latter includes `decided_by_compiler`. Add `refused` to `accepted` for the total. The comparison coverage counts, including `not_compiled`, overlap the decision counts. |
| `emitted_result` | compiler answers when per-reader results exist. `equal` counts equal outputs, `refused` counts compiler refusals. The summary may have only the aggregate counts. |
| `unconfirmed_now` | current answers for readers with a refusal or a hold in the summary's `unconfirmed` list. This subset can include earlier problems that cleared. Do not add it to the totals. |
| `released_rows` | differing rows accepted through code comparison, grouped by the evidence of where they are compiled. A `compiled_here` row has evidence in this reader. Other readers may compile it too. |

## Time and memory

For an open-source C++ project with 104 commands at `-std=gnu++17` using
g++ 13, the earlier parse census took 2.3 minutes with eight shared
x86_64 workers, about 15 CPU minutes, a 400 MB peak worker and a 13 MB
store per 100 commands.

Part B on the 104 commands took 493 seconds with four workers on
aarch64. The compiler comparison accounted for 21.7 seconds of that
time and 80.6 CPU seconds in the compilers. Sampling once a second
showed up to 376 MiB for one compiler process and 1.31 GiB of combined
compiler RSS. The largest Slip worker reached 834 MiB and the main
process 1.32 GiB. The store reached at least 3.3 GiB during the run
and occupied 1.3 GiB at the end. Allow extra disk space for scratch
files, assembly and logs.

`emitted_time.seconds` and `emitted_time.compiler_cpu_seconds` in the
summary measure the comparison within the run. Allow headroom for
the coordinator, concurrent compilers and filesystem cache in addition
to the worker budget. Larger include trees can raise all of these costs.

- Without `-j` Slip takes one worker for each CPU.
- `--memory <size>`, such as `--memory 24G`, is what all workers together may use. Without it Slip takes the
  memory of the machine, or of the container, less a tenth and at least 2 GiB. It starts fewer workers when
  the memory is short, so on a shared machine give this number.
- `--observer-timeout <seconds>` ends a unit that takes longer. The default is one hour.

These options apply to both `parse` and `migrate run`.

## If something fails

| What you see | What to do |
|---|---|
| Slip does not build | report the first error; stop |
| step 3 names another library version than the compiler's | stop, report the number |
| `excluded unsupported_flag` is not 0 | list the options as in Part A and report them; try once with `mkdb.py --drop=<option>` and say so |
| `excluded missing_file` is not 0 | the database names files that are not there: build them, or leave the entries out |
| `excluded unsupported_compiler` is not 0 | these commands name a compiler that Slip does not know, often a wrapper script; put the real compiler into the copy |
| many units with "file not found" | a generated header is not built, or the GCC folder is wrong |
| `failed memory`, or `job killed_memory` is not 0 | a smaller `-j` or a larger `--memory`, with a new `--store` |
| `failed timeout` | a larger `--observer-timeout`, with a new `--store` |
| a parse run is killed or hangs | halve `-j`, try once more, report both |
| `stop_reason` is `fold_error` | a unit of the database does not parse: the reduced database missed it; report the count of `observer_errors` |
| nearly everything stays, under `S1:dependency` | code that uses `OLD` is not owned; see the first point on ownership |
| status 2 with `unlisted_declaring_file` | `--unlisted-readonly` is missing |
| status 2 with `closure_gap` | an owned directory has no `--unobserved`; add it and say so |
| `migrate run` exits at once with another message about `--owned`, unlisted files or ownership | report the message with names replaced; do not guess other flags |
| `migrate run` exits with "harness" in the message | `SLIP_HARNESS=1` was not exported |

## The report, in this order

1. Machine: OS release, compiler version, cores, memory. Slip's `--version` line and commit.
2. Steps 1 to 3: results as asked above.
3. Part A.
4. Part B.
5. Part C counts, if attempted.
6. Every place where this procedure was wrong or unclear, with the form that worked.
