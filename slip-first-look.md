# Slip first look: instructions for an agent (v0, 2026-12-27)

You are asked to run **Slip** (a C++ refactoring tool that moves a root namespace across a code base) on one
component of a private code base, **without changing any source file**, and to report **counts and anonymized
error kinds only**. This is a first look: it tells the Slip developers whether the tool's front end reads this
code and which kinds of refusals it meets. It is not the migration itself.

Status of this text: v0.1 (2026-12-27; three corrections to Part B after a rehearsal on a small project). It was assembled from the project's internal recipe and has been rehearsed on Debian
with LLVM as the code base, **not** on RHEL. If a command here is refused as written, that is itself a result:
report the first error line and stop that part.

## Rules (they outrank every step)

1. **Read-only.** No step may modify the code base. Slip writes only into the directories you give it
   (`--store`, `OUT`). Work on a clean checkout; run `git status --short` in it before and after and report
   that it is unchanged. Never apply the patch Slip may write.
2. **Nothing identifying leaves the machine.** The report may contain: numbers; Slip's own words (statuses,
   reasons, option names); compiler and library versions; C++ standard; error texts **with every identifier,
   path, namespace, macro and string of the code base replaced** (`A`, `B`, `ns1`, `file1.h`). No file names,
   no namespaces, no type or function names, no source lines, no directory layout.
3. **A problem is reported, not worked around.** Do not patch Slip, the front end (`kiln/`, a submodule) or
   the code base to get further, except where a step says so.
4. If a step runs longer than about 30 minutes or a process passes about 2 GB per job, stop it with SIGTERM
   (never SIGKILL the top `slip` process: its workers must end with it), and report how far it got.

## What you need from the owner

- Which component: an application or top-level library **with its tests** that nothing outside it includes,
  about 30 to 300 compile commands, that builds at `-std=gnu++17` with GCC 13.
- The old root namespace (`OLD`) and the new one (`NEW`), as written in code without `::`.
- Which directories of the checkout Slip may edit (the component's own sources and its generated files):
  the "owned" paths. Everything else is read-only.

## Step 0: build the component normally

Configure and build the component as usual at `-std=gnu++17`, so that every generated header exists, with
`CMAKE_EXPORT_COMPILE_COMMANDS=ON` (or the build system's equivalent). You need a `compile_commands.json`
that holds **only the component's commands** (its sources and its tests). If the build tree's database holds
more, filter it by the component's directories.

## Step 1: build Slip

Same prerequisites as building its front end (Kiln); Rust is pinned by `rust-toolchain.toml`.

```
git clone --recurse-submodules git@github.com:christopherfretz/slip.git
cd slip
git checkout f5ed9e7101612f769e4f41be2cc29527c5f11fcb
git submodule update --init --recursive
cargo build --release -p slip_cli --bin slip
./target/release/slip --version
```

Report: did it build; the `--version` line; if not, the first error.

## Step 2: a copy of the database that names GCC 13's folder

On a machine with more than one GCC the front end may otherwise read another libstdc++ than the compiler
does. Save as `mkdb.py` and run `python3 mkdb.py compile_commands.json db.json /path/to/the/g++`
(the g++ of gcc-toolset-13 that the commands use):

```python
import json, os, re, shlex, subprocess, sys
src, dst, gxx = sys.argv[1:4]
drop = set()
if len(sys.argv) > 4:                 # a parse.err: leave out the files it names
    for line in open(sys.argv[4]):
        m = re.match(r'slip: [^:]+: (.*?): ', line)
        if m:
            drop.add(os.path.normpath(m.group(1)))
d = subprocess.check_output([gxx, '-print-libgcc-file-name']).decode().strip().rsplit('/', 1)[0]
cxx = re.compile(r'(.*-)?[gc]\+\+(-[0-9.]+)?$')
out, not_cxx, dropped = [], 0, 0
db = json.load(open(src))
for e in db:
    a = e.get('arguments') or shlex.split(e['command'])
    c = 1 if os.path.basename(a[0]) == 'ccache' else 0
    if not cxx.match(os.path.basename(a[c])):
        not_cxx += 1                  # C and Fortran entries are left out
        continue
    f = os.path.normpath(os.path.join(e.get('directory', ''), e['file']))
    if f in drop or os.path.normpath(e['file']) in drop:
        dropped += 1
        continue
    e = dict(e)
    e.pop('command', None)
    e['arguments'] = [a[c], '--gcc-install-dir=' + d] + a[c + 1:]
    out.append(e)
json.dump(out, open(dst, 'w'), indent=1)
print(len(db), 'entries;', not_cxx, 'not C++;', dropped, 'named in the error file;', len(out), 'kept;',
      'GCC folder ends in', d.rsplit('/', 2)[-2:])
```

Report: the counts it prints and the last two parts of the GCC folder (for example `x86_64-redhat-linux/13`).
Check the "not C++" count against what you expect: an entry whose compiler word is not recognized as `g++` /
`c++` (with a prefix or a version suffix, or behind `ccache`) is left out too.

## Step 3: which library does the front end read (once)

Write `which.cpp` in a scratch directory:

```cpp
#include <cstddef>
template <int R, long D> struct front_end_reads;
front_end_reads<_GLIBCXX_RELEASE, __GLIBCXX__> x;
```

Make `which.json`: a database with ONE entry copied from `db.json`, whose `file` (and the source argument in
`arguments`) is `which.cpp`. Then:

```
./target/release/slip parse --db which.json --store /scratch/slip-st0 -j 1
```

It must fail with an error that names `front_end_reads<13, <a date>>`. Report the two numbers. If the first is
not 13, stop and report: every later figure would be about the wrong library.

## Part A: the parse census

```
S=./target/release/slip
$S parse --db db.json --store /scratch/slip-st-a --limit 50 -j 8 > parse50.out 2> parse50.err   # a trial
$S parse --db db.json --store /scratch/slip-st-b -j 8 > parse.out 2> parse.err                  # everything
```

Use a new, empty `--store` directory for each run. Exit status 1 only means that some units are not `ok`. `-j` is the number of worker processes; start with 8 and
report the memory you saw. `parse.out` ends with count lines: `plan`, `observers`, `excluded <reason> <n>`,
`selected`, `shard <status> <n>`, `job <end> <n>`, `wall`, `peak_rss <bytes> <file>`, `run <path>`.
`parse.err` has one line for each unit that is not `ok`: `slip: <status>: <main file>: <first line of the
message>`.

Report for Part A:
- the count lines, **without** the file of `peak_rss` and without the `run` line (they hold paths);
- units refused, grouped by KIND of first error, with a count per kind and the error text with identifiers
  replaced. Group by the shape of the message, for example: "unknown option `-fX`" (option names are fine to
  report), "file not found" (say whether it is a generated header, a system header or a project header, not
  its name), "no member named A in B", "call is ambiguous", "static assertion failed", a crash or timeout;
- for the **three most frequent kinds**, if you can: a minimized, standalone C++ file (identifiers renamed,
  nothing of the code base left) that shows the same error with the same compiler flags, plus those flags
  without paths (`g++ -std=gnu++17 -O2 -DNDEBUG ...`). Check that GCC 13 itself accepts the file. This is the
  most useful thing in the whole report: each such file becomes a fix in the front end the same day;
- wall time and peak memory.

If more than a quarter of the units are refused, stop after Part A.

## Between A and B: a database without the refused units

One unit that the census refuses stops the whole run of Part B (`stop_reason` `fold_error`, nothing planned).
So Part B gets a database without the files named in `parse.err`:

```
python3 mkdb.py compile_commands.json db-b.json /path/to/the/g++ parse.err
```

Check that the "named in the error file" count it prints equals the number of refused units of Part A. If it
is lower, the paths did not match: report that and remove the entries by hand.

## Part B: the first judgment

```
export SLIP_HARNESS=1
S=./target/release/slip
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

`--owned` is given once per directory or file that Slip may edit; with `--unlisted-readonly` every other file
is read-only. Three things about ownership decide whether this step says anything:

- **Own the code that USES `OLD`, not only the code that declares it.** An entity stays where it is when a
  file that names it is read-only (`S1:dependency` in the summary). Every directory of the component, tests
  and generated sources included, is an `--owned`.
- **Give `--unobserved` with the same path as each `--owned`.** Without it, a source file under an owned
  directory that no command of the database compiles (the entries left out above are such files) stops the
  run with status 2 and the word `closure_gap`.
- `$OUT/final.patch` holds source text of the code base. It stays on the machine.
 `--closed-world` declares that the database holds every build of this code. The run proposes to
move everything under `OLD`, re-reads the edited image and judges it; with two judgments it will very likely
publish nothing. That is expected and is not a failure of this step.

Report for Part B:
- the exit status, wall time, peak memory;
- whether `$OUT/final.patch` exists and its size in lines (not its content);
- from `$OUT/summary.json`: only values that are numbers or Slip's own words. In particular `stop_reason`,
  and for `rounds[0]`: `movers`, `stayers` (or `attempted`), the keys and numbers of `stay_seeds_by_rule`
  and `sites_by_reason`. If a value contains a name or path of the code base, leave it out;
- the last five lines of `migrate.log` with identifiers and paths replaced;
- `git status --short` of the checkout: unchanged.

**Keep `OUT` and the stores.** A counting script that prints counts only from them follows with the next
version of these instructions.

## If something fails

| What you see | What to do |
|---|---|
| Slip does not build | report the first error; stop |
| `slip: ... unknown option` for a compiler flag of the commands | report the flag (flags are not secret); try once with that flag removed from the database copy and say so |
| step 3 names another library than 13 | stop, report the number |
| a parse run is killed or hangs | halve `-j`, try once more, report both |
| `stop_reason` is `fold_error` | a unit of the database does not parse: the reduced database missed it; report the count of `observer_errors` |
| status 2 with `closure_gap` | an owned directory has no `--unobserved`; add it and say so |
| `migrate run` exits at once with another message about `--owned` / unlisted files / ownership | report the message with names replaced; do not guess other flags |
| `migrate run` exits with "harness" in the message | `SLIP_HARNESS=1` was not exported |

## The report, in this order

1. Machine: OS release, GCC version, cores, memory. Slip `--version`.
2. Steps 1 to 3: results as asked above.
3. Part A. 4. Part B. 5. Every place where these instructions were wrong or unclear, with the form that worked.
