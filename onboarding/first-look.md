# First look: does Slip read this code base?

Slip is a C++ refactoring tool. Its first large transformation moves the declarations of one root namespace
into another across a whole code base and proves that every name still resolves to the same thing. This
procedure runs Slip on one component of a C++ code base **without changing any source file** and produces a
short report: whether Slip's front end reads the code, which kinds of refusals it meets, and what stops a
first migration run. It is a first look, not the migration.

Status: v0.2. Rehearsed on Debian 13 with GCC 13 at `-std=gnu++17` on a small project and on LLVM; not yet on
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
4. If a step runs longer than about 30 minutes, or a worker process passes about 2 GB, stop it with SIGTERM
   (never SIGKILL the top `slip` process: its workers must end with it) and report how far it got.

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

The prerequisites are a Rust toolchain (the version is pinned by `rust-toolchain.toml`) and what the front
end in `kiln/` needs to build.

```
git clone --recurse-submodules -b probes/onboarding git@github.com:christopherfretz/slip.git
cd slip
cargo build --release -p slip_cli --bin slip
./target/release/slip --version
git rev-parse HEAD
```

Below, `S` is the absolute path of `target/release/slip` and `K` the absolute path of this `onboarding`
folder.

Report: did it build; the `--version` line; the commit; if it did not build, the first error.

## Step 2: a copy of the database that names the compiler's own folder

On a machine with more than one GCC the front end may otherwise read another libstdc++ than the compiler
does.

```
python3 $K/mkdb.py compile_commands.json db.json /path/to/the/g++
```

with the `g++` that the commands use. It keeps the C++ entries and prints counts.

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

`-j` is the number of worker processes; start with 8 and report the memory you saw. Exit status 1 only means
that some units are not `ok`. `parse.out` ends with count lines: `plan`, `observers`, `excluded <reason> <n>`,
`selected`, `shard <status> <n>`, `job <end> <n>`, `wall`, `peak_rss <bytes> <file>`, `run <path>`.
`parse.err` has one line for each unit that is not `ok`: `slip: <status>: <main file>: <first line of the
message>`.

Report for Part A:
- the count lines, **without** the file of `peak_rss` and without the `run` line (they hold paths);
- the refused units, grouped by KIND of first error, with a count per kind and the error text with
  identifiers replaced. Group by the shape of the message, for example: "unknown option `-fX`" (option names
  are fine to report), "file not found" (say whether it is a generated header, a system header or a project
  header, not its name), "no member named A in B", "call is ambiguous", "static assertion failed", a crash or
  a timeout;
- for the **three most frequent kinds**, if you can: a minimized, standalone C++ file (identifiers renamed,
  nothing of the code base left) that shows the same error with the same compiler flags, plus those flags
  without paths (`g++ -std=gnu++17 -O2 -DNDEBUG ...`). Check that the compiler itself accepts the file. This
  is the most useful part of the report: each such file becomes a fix in the front end;
- wall time and peak memory.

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
- `$OUT/final.patch` holds source text of the code base. It stays on the machine.

Report for Part B:
- the exit status, wall time, peak memory;
- whether `$OUT/final.patch` exists and its size in lines (not its content);
- from `$OUT/summary.json`: only values that are numbers or Slip's own words. In particular `stop_reason`,
  and for `rounds[0]`: `movers`, `stayers` (or `attempted`), the keys and numbers of `stay_seeds_by_rule`
  and `sites_by_reason`. If a value contains a name or a path of the code base, leave it out;
- the last five lines of `migrate.log` with identifiers and paths replaced;
- `git status --short` of the checkout: unchanged.

**Keep `OUT` and the stores.** A later version of this folder brings a script that prints counts only from
them.

## If something fails

| What you see | What to do |
|---|---|
| Slip does not build | report the first error; stop |
| `slip: ... unknown option` for a compiler flag of the commands | report the flag; try once with that flag removed from the database copy and say so |
| step 3 names another library version than the compiler's | stop, report the number |
| a parse run is killed or hangs | halve `-j`, try once more, report both |
| `stop_reason` is `fold_error` | a unit of the database does not parse: the reduced database missed it; report the count of `observer_errors` |
| status 2 with `closure_gap` | an owned directory has no `--unobserved`; add it and say so |
| `migrate run` exits at once with another message about `--owned`, unlisted files or ownership | report the message with names replaced; do not guess other flags |
| `migrate run` exits with "harness" in the message | `SLIP_HARNESS=1` was not exported |

## The report, in this order

1. Machine: OS release, compiler version, cores, memory. Slip's `--version` line and commit.
2. Steps 1 to 3: results as asked above.
3. Part A.
4. Part B.
5. Every place where this procedure was wrong or unclear, with the form that worked.
