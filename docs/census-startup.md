# How many units the start-up rule would refuse

`slip census start-up` counts the units of a compilation database that the start-up rule would refuse IF it were applied
([the rule](../spec/landed/exec/WP-651.md)). It is no bound for a move: units that this does not reach make it too high,
a start-up that it adds too low. Two classes: refused "in any case", that is, whatever the constants do, or only because
of constants that are not declared so, as `int X<T>::m = 3;` or `int x = 5;`. The second will fall, but g++ runs some.
```bash
git clone --recurse-submodules https://github.com/christopherfretz/slip.git && cd slip && git rev-parse HEAD
KILN_DEFAULT_GCC=/path/to/g++ cargo build --release -p slip_cli --bin slip
./target/release/slip census start-up --db /path/to/compile_commands.json --out census
```
- Slip reads the C++ headers of the g++ in `KILN_DEFAULT_GCC` (else of the newest GCC below `/usr`), not of the g++ in a
  command. With two GCCs, set the more frequent one, and in a copy of the database add `--gcc-install-dir=<dir>` to the
  commands of the other: the output of `dirname $(<that g++> -print-libgcc-file-name)`, as a database runs no shell.
- The build needs git, rustup, a C linker, 4 GB of disk, 8 GB of memory, half an hour of CPU. Keep the clone in place.
- Read `summary.txt` first; the exit code is 0 even if units failed. It warns of compilers that may take other headers.
  If entries were LEFT OUT or units FAILED, use a copy of the database: remove a wrapper before the compiler and an
  option in its table of entries as `unsupported_flag`. For `[-Werror...]` add `-Wno-error` last, and `-Wno-error=x` for a
  `-Werror=x` in the command. Not `-w`: it can change what the front end finds constant.
- The count is of the units that the rule refuses, not of what your compiler starts. The two differ in two open classes,
  of which `summary.txt` has examples: only a compiler makes the variable of a template, as g++ for the default argument
  `void h(int a = g<int>());` that no call takes (too low); it finds or runs a constant otherwise (both ways).
- What your compiler starts is asked of the objects of a build that you have. The script needs Python 3, `nm` and
  `c++filt`, and takes seconds to minutes. The first form needs no Slip; for LTO objects set `NM=gcc-nm`:
  ```bash
  python3 scripts/census-objects.py --objects-from /path/to/compile_commands.json
  python3 scripts/census-objects.py --objects-from /path/to/compile_commands.json --census census
  ```
- It writes only to `--out`. The same command again goes on after an interrupt and tries FAILED units again. After a
  change of the files give a new `--out`. `-j N` units at once (default: the cores), fewer under a job server
  `--jobserver-auth=fifo:<path>`, one under a job server of another form. A unit took 4 s of a core and 130 MiB, at
  most 360 MiB (300 units of LLVM and clang).
- Send back the lines of `summary.txt` above the line `NAMES FROM YOUR CODE`, every line that the script prints, and the
  commit that `git rev-parse` printed. They hold no text of your code: only fixed sentences, numbers, and the versions
  and the digest of Slip. Below that line are paths, options, texts of errors and names of constants; the other files
  name your code too.
- Useful too if units FAILED: the table of first errors below that line. Read it before you send it, and leave out each
  row with words of yours. What stood in quotes is `...` there, but the text of an `#error`, of a `static_assert` or of a
  `deprecated` is as you wrote it. `failed.jsonl` has the whole message and the file of each unit, for you alone.

## What the numbers say

The census says how many of your files the start-up rule would refuse to rewrite without your word, if it were on. The
object check says in how many files your own compiler really runs start-up code for a variable made from a template, the
only thing the rule is about. Neither is exact.

- The census is usually too high: most refusals are "only because of constants", values that Slip cannot yet show your
  compiler computes before the program starts. It can be too low where g++ makes a variable that Slip's reader does not.
- The object check cannot see such variables when they are private to one file, so its middle number can be too low and
  its wide number too high.
- If the census's total is at most about 1 % of your files, the rule can be on by default, and you accept the listed
  files once. If the low number of your compiler is above about 5 %, no rule of this kind is cheap for you: off by
  default, accepted per run.
- In between, two cells of the joined table decide. Files where the compiler starts something and the census saw
  nothing: the rule leaks, and that is to be fixed before you rely on it. Files refused only for constants where the
  compiler starts nothing: these are to be refused no longer by default.
