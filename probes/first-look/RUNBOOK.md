# A first look at a code base with Slip

This is for one developer who has built Slip and its front end before. It takes a
code base that moves from one namespace to another, and gives two things: which
of its files the front end accepts (the census), and how far the first plan of
the migration gets (the run). At the end you have a page of numbers. Nothing in
it names your code.

**No step here changes a source file.** `slip parse` writes only into its
`--store` folder. `slip migrate run` has no option that writes into the sources,
and writes only into the folders and files that its command line names.

You set these once in the shell that you use for all steps. Take a `WORK`
folder that is empty and lies outside the sources and the build folder.

```bash
SLIP_SRC=...     # the checkout of Slip
BUILD=...        # the build folder of your code, with its compile_commands.json
WORK=...         # an empty folder for everything that these steps write
FROM=...         # the namespace that the code leaves, such as old or a::b
TO=...           # the namespace that it goes to
KIT=$SLIP_SRC/probes/first-look
SLIP=$SLIP_SRC/target/release/slip
mkdir -p "$WORK"
```

If `CARGO_TARGET_DIR` is set in your shell, `SLIP` lies in that folder instead.

## 1. What you need

- **Slip**: this branch, `probes/first-look`. It is commit `f5ed9e7101612f76` of
  the main branch and this folder, with no change to the tool. The front end is
  the submodule `kiln` at `67e0dfad13bc271b`:

  ```bash
  cd "$SLIP_SRC"
  git submodule update --init kiln
  git submodule status        # 67e0dfad13bc271b..., with no + or - before it
  cargo build --release -p slip_cli --bin slip
  "$SLIP" --version
  ```

- **Python** 3.6 or later. `counts.py` and `make-db.py` need no package.
- **Disk**: @@DISK@@
- **A configured build of your code with its generated headers.** The front end
  reads the same files as your compiler. A header that the build writes must be
  there. A finished build of the targets that you look at is the safe way. The
  object files are not needed.

## 2. The database

Slip reads a `compile_commands.json`. With CMake and the Makefile or Ninja
generator:

```bash
cmake -S <your sources> -B "$BUILD" -DCMAKE_EXPORT_COMPILE_COMMANDS=ON
```

**Which standard library.** Your compiler knows its own headers. The front end
looks for them, and with more than one GCC on the machine it can take those of
another version. Use the compiler that the commands name:

```bash
CXX=g++                                   # the first word of your commands
dirname "$($CXX -print-libgcc-file-name)"           # the folder of this GCC
ls -d "$(dirname "$(dirname "$($CXX -print-libgcc-file-name)")")"/*/
```

If the second command lists one folder, and it is that of the first command,
leave `--gcc-install-dir` out below. If it lists more than one, or if your GCC is
not the one of the system, put it in. It is for GCC: with clang as your compiler
leave it out.

**The copy.** `make-db.py` writes a changed copy and leaves your file as it is:

```bash
python3 "$KIT/make-db.py" --in "$BUILD/compile_commands.json" --out "$WORK/commands.json" \
  --gcc-install-dir "$(dirname "$($CXX -print-libgcc-file-name)")"
```

It prints how many commands it wrote and how many it changed. If the number with
the GCC folder is smaller than the number of commands, the others name a compiler
that is not GCC, or a wrapper script. Two more options
are for section 5: `--drop=<word>` leaves a compiler option out, and
`--std gnu++17` changes the language standard. Do not change the standard unless
the code needs it. The script refuses to write over a file, so remove the old
copy before you make a new one.

## 3. The two commands

### 3.1 The census

First 50 files, to see that the set-up is right:

```bash
"$SLIP" parse --db "$WORK/commands.json" --store "$WORK/store-trial" --limit 50 \
  > "$WORK/trial.out" 2> "$WORK/trial.err"
echo "status $?"
python3 "$KIT/counts.py" --parse-out "$WORK/trial.out" --parse-err "$WORK/trial.err"
```

Status 0: every file was accepted. Status 1: some were not, which is a result and
no failure. For any other status see section 5. If most of the 50 are refused,
look at `$WORK/trial.err`: one line for each refused file, with the first error.
One cause for many files is nearly always the set-up. Cure it with section 5
before you go on.

Then all of them, with a new store:

```bash
"$SLIP" parse --db "$WORK/commands.json" --store "$WORK/store-census" \
  > "$WORK/parse.out" 2> "$WORK/parse.err"
echo "status $?"
```

What it writes: the store, and the two text files. It reads your sources.

### 3.2 The run

It makes the first plan of the migration and judges it twice. It takes much
longer than the census (section 4), so read the census first.

**The run needs a database in which every file is accepted.** One refused file
stops it before the first plan, with `run_stop fold_error`. So make a second
copy without the files that `parse.err` names. It has the options of your first
copy already, so give none of them again:

```bash
python3 "$KIT/make-db.py" --in "$WORK/commands.json" --out "$WORK/run-commands.json" \
  --without-refused "$WORK/parse.err"
```

It prints how many of the commands are left. Then:

```bash
SLIP_HARNESS=1 "$SLIP" migrate run --db "$WORK/run-commands.json" --from "$FROM" --to "$TO" \
  --closed-world --placement-assumptions --judged-control --judge-rounds 2 \
  --owned <folder> --unobserved <the same folder> \
  --owned <next folder> --unobserved <the same folder> \
  --readonly "$BUILD" \
  --unlisted-readonly \
  --store "$WORK/store-run" --rounds-dir "$WORK/rounds" --summary "$WORK/summary.json" \
  > "$WORK/run.out" 2> "$WORK/run.err"
echo "status $?"
```

- `--owned` names a folder, or a file, that the migration may change. It owns all
  that lies in it. Name the code that **declares** things in `FROM` and also the
  code that **uses** them: what a file that is not owned uses cannot move, and
  with too few folders here nearly everything stays (`by_rule S1:dependency`).
- `--unobserved` with the same folder says that files in it which no command
  compiles are left out on purpose, such as sources for another system and the
  files that the census refused. Without it the run stops at the first such
  source file. It changes nothing for a file that is in the database.
- `--readonly` names what must stay as it is: other code, third-party folders,
  the build folder. The longest path wins, so a generated header that the
  migration may change can be `--owned` inside a `--readonly` build folder.
- `--unlisted-readonly` makes every file that you did not list read-only. Without
  it the run stops if such a file declares something in `FROM`, and names the
  file. Leave it out once if you want to see that list.
- `--placement-assumptions` belongs to `--closed-world`. The run says so if it
  has to switch it off.
- `--closed-world` says that the database has every file that uses this code.
  For a first look at a part of the code base that is not true, and the numbers
  are then those of the part.
- There is no `--patch` here, so no patch is written. What it writes: the store,
  the folder of `--rounds-dir`, the file of `--summary`, and the two text files.
- To stop it, send SIGTERM to the `slip` process that you started
  (`kill <its number>`), never SIGKILL. It then stops its workers and gives the
  store free.

A status other than 0 is usual here: two judgments seldom end a migration.
`$WORK/summary.json` is there if the run got to its end.

## 4. Time and memory

@@FIGURES@@

- `-j <n>` is the number of files at the same time. Without it Slip takes one for
  each CPU.
- `--memory <size>`, such as `--memory 24G`, is what all of them together may
  use. Without it Slip takes the memory of the machine, or of the container, less
  a tenth and at least 2 GiB. It starts fewer files at a time when the memory is
  short, so on a shared machine give it a number instead of a small `-j`.
- `--observer-timeout <seconds>` ends a file that takes longer; `0` switches it
  off. Such a file is counted as `failed timeout`.

All three work for both commands.

## 5. When a step fails

| What you see | What to do |
|---|---|
| `git submodule status` shows `+` or `-` | `git submodule update --init kiln`, then build again |
| status 2 and a usage text | an option is wrong or is there twice; the first line says which |
| status 3, `the store is busy` | another `slip` uses this store. Wait for it, or give a new `--store` |
| status 3 with another line | the line says what cannot be read: the database, a policy, a folder of `--owned` |
| `excluded missing_file` is not 0 | the database names files that are not there. Generate them, or leave them out |
| `excluded unsupported_compiler` is not 0 | these commands name a compiler that Slip does not know, often a wrapper script. Put the real compiler into the copy |
| `excluded unsupported_flag` or `unknown_option` | the front end does not know an option. `make-db.py --drop=<option>` leaves it out. Do this only for options that change no meaning, such as warnings and tuning |
| many `missing_header` | a generated header is not built yet, or the GCC folder is wrong. The first line of `parse.err` names the header |
| errors in headers of the standard library | the GCC folder of section 2. Compare it with what `g++ -E -v` prints |
| many `builtin_or_attribute` | the headers of another compiler are read; see the GCC folder |
| `failed timeout` | a larger `--observer-timeout`, with a new store |
| `failed memory` or `job killed_memory` | a smaller `-j`, or a larger `--memory` |
| `failed crash` | a defect of the tool. The class and the number are what we need; do not send the file |
| the run stops with `closure_gap` | it lists owned source files that no command compiles. Give `--unobserved` with the same folder as each `--owned` |
| `run_stop fold_error`, and `has errors` in `run.err` | a file of the database is refused. Make the second copy of section 3.2 again, from the `parse.err` of the whole census |
| nearly all is under `S1:dependency` | the code that uses `FROM` is not all `--owned` |
| the run stops with `unlisted_declaring_file` | that file declares something in `FROM`. List it with `--owned` or `--readonly`, or add `--unlisted-readonly` |
| `migrate run` is an unknown command | `SLIP_HARNESS=1` is missing before the command |
| `summary.json` is not there | the run stopped before its end; the last lines of `run.err` say why |
| `counts.py` prints one line that begins with `counts.py:` | the line names the option whose file it cannot read |

After a change to the database or an option take a new `--store` folder.

## 6. The numbers

```bash
python3 "$KIT/counts.py" --parse-out "$WORK/parse.out" --parse-err "$WORK/parse.err" \
  --summary "$WORK/summary.json" \
  --rounds-dir "$WORK/rounds" --store "$WORK/store-run" --slip "$SLIP" > "$WORK/counts.txt"
```

Leave out what you do not have: the second line without a run's summary, the
third (all three options) without a judgment.

What it prints, one number on each line:

| Begins with | Is |
|---|---|
| `command` | commands in the database: listed, excluded by reason, taken |
| `shard` | files by result: `ok`, `diagnosed` (errors in the code as the front end sees it), `rejected` (the command), `failed` (time, memory, crash) |
| `job` | how the worker processes ended |
| `refused_unit` | files that were not `ok`, by the kind of their first error |
| `census wall_ms`, `census peak_rss_mib` | time of the census, and memory of its largest worker |
| `run_stop`, `run rounds` | why the run ended, and its number of plans |
| `plan_1` | of the first plan: entities that move and that stay, and by which rule; places that were not written, by reason |
| `census` with `movers`, `by_rule`, `by_class` | the same for the last plan |
| `judged_control` | why the judge stopped, its judgments, and what it kept back, by reason |
| `phase` | time and memory of each part of the run |
| `judgment_1` | files that the first judgment accepted, and what it did not accept, by rule, cause and kind |

Every word that it prints stands in the script. A word of your files that is not
in the script's lists is counted as `other`. There is no path, no name and no
source text in the output, and an error prints a fixed line.
`python3 "$KIT/counts_test.py"` checks this.

**Read `counts.txt` before you send it. Send this file and nothing else**: not
`parse.err`, not `run.err`, not `summary.json` and not a store. Those hold paths,
names and source text.
