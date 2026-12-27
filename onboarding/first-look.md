# First look: does Slip read this code base?

Slip is a C++ refactoring tool. Its first large transformation moves the declarations of one root namespace
into another across a whole code base and proves that every name still resolves to the same thing. This
procedure runs Slip on one component of a C++ code base **without changing any source file** and produces a
short report: whether Slip's front end reads the code, which kinds of refusals it meets, and what stops a
first migration run. It is a first look, not the migration.

Status: v0.5. Rehearsed on Debian 13 with GCC 13 at `-std=gnu++17` on a small project and on LLVM; not yet on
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
3. **A problem is reported, not worked around.** Do not patch Slip, its front end (`kiln/`, a submodule) or
   the code base to get further, except where a step says so.
4. If a step runs longer than three times what "Time and memory" below gives for its number of units and CPUs,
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

Run steps 2 and 3 and Part A in the folder that holds the component's `compile_commands.json` (its build
folder), or in an empty folder with the full path of that file in the commands: `db.json`, `parse.out` and the
other files are written where you stand.

Report: did it build; the `--version` line; the commit; if it did not build, the first error.

## Step 2: a copy of the database that names the compiler's own folder

On a machine with more than one GCC the front end may otherwise read another libstdc++ than the compiler
does.

```
python3 $K/mkdb.py compile_commands.json db.json /path/to/the/g++
```

with the `g++` that the commands use. It keeps the C++ entries and prints counts.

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
python3 $K/mkdb.py compile_commands.json db-b.json /path/to/the/g++ parse.err
```

Check that the "named in the error file" count it prints equals the number of refused units of Part A. If it
is lower, the paths did not match: report that and remove the entries by hand.

## Part B: the first judgment

```
export SLIP_HARNESS=1
ROOT=/path/to/the/checkout
OUT=/scratch/slip-b            # new and empty
mkdir -p $OUT
$S migrate run --db db-b.json --from OLD --to NEW \
  --closed-world --placement-assumptions --judged-control --judge-rounds 2 --max-rounds 12 \
  --relative-to $ROOT \
  --owned $ROOT/path/of/the/component  --unobserved $ROOT/path/of/the/component \
  [--owned <another owned path> --unobserved <the same path> ...] \
  --unlisted-readonly \
  --store $OUT/store --patch $OUT/final.patch --vfs $OUT/vfs.json --declared $OUT/declared \
  --rounds-dir $OUT/rounds --summary $OUT/summary.json -j 8 > $OUT/migrate.log 2>&1
echo "exit $?"
```

`--closed-world` declares that the database holds every build of this code. The run proposes to move
everything under `OLD`, re-reads the edited image and judges it; with two judgments it will very likely
publish nothing. That is expected and is not a failure of this step. Three things about ownership decide
whether the step says anything:

- **Own the code that USES `OLD`, not only the code that declares it.** An entity stays where it is when a
  file that names it is read-only (`S1:dependency` in the summary). Every directory of the component, tests
  and generated sources included, is an `--owned`; with `--unlisted-readonly` every other file is read-only.
- **Give `--unobserved` with the same path as each `--owned`.** Without it, a source file under an owned
  directory that no command of the database compiles (the entries left out above are such files) stops the
  run with status 2 and the word `closure_gap`.
- `$OUT/final.patch` holds source text of the code base. It stays on the machine. With `--patch` the run
  writes what it would change into that file and changes no source file.

`--readonly <path>` names a directory or a file that Slip must not edit. With `--unlisted-readonly` every
file under no `--owned` path is read-only already, so this procedure needs no `--readonly`. If a directory
INSIDE an owned one must not be edited (a copy of a third-party library, for example), say so in the report
instead of trying options: the procedure was not rehearsed with that.

Report for Part B:
- the exit status;
- the output of the counting script:

  ```
  python3 $K/counts.py --summary $OUT/summary.json --rounds-dir $OUT/rounds --store $OUT/store --slip $S
  ```

  If the run stopped before its first judgment, leave out the last three options;
- the size of `$OUT/final.patch` in lines (not its content). An empty file with exit status 0 is the normal end
  of a run that used up its two judgments;
- the last five lines of `migrate.log` with identifiers and paths replaced;
- `git status --short` of the checkout: unchanged.

**Keep `OUT` and the stores** until the report is answered.

To stop a run, send SIGTERM to the `slip` process that you started (`kill <its number>`), never SIGKILL.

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
| `by_rule -:abandoned` | what the run left where it is because its judgments were used up. With `--judge-rounds 2` this is normally every entity, with `movers 0` and `run_stop budget_exhausted`: no refusal, and nothing about how much can move |
| `judged_control` | why the judge stopped, its judgments, and what it kept back, by reason |
| `phase` | time and memory of each part of the run |
| `judgment_1`, `judgment_2` | units that the first two judgments accepted, and what they did not accept, by rule, cause and kind |

## Time and memory

Measured on 104 units of LLVM's Clang libraries and their tests, g++ 13 at `-std=gnu++17`, x86_64, 8 CPUs that
other work shared, as figures for 100 units:

| | CPU time | Wall time, 8 workers | Largest worker | Store |
|---|---|---|---|---|
| the census | 15 min | 2.3 min | 400 MB | 13 MB |
| the run of Part B, two judgments | 170 to 185 min | 31 to 34 min | 550 MB, and 970 MB for `slip` itself | 800 MB, and 50 MB for `summary.json` |

All processes of the run together took up to 3.4 GB. Units that include more take more of everything.

- Without `-j` Slip takes one worker for each CPU.
- `--memory <size>`, such as `--memory 24G`, is what all workers together may use. Without it Slip takes the
  memory of the machine, or of the container, less a tenth and at least 2 GiB. It starts fewer workers when
  the memory is short, so on a shared machine give this number.
- `--observer-timeout <seconds>` ends a unit that takes longer. The default is one hour.

All three work for both commands.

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
5. Every place where this procedure was wrong or unclear, with the form that worked.
