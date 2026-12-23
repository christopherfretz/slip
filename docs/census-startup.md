# How many units the start-up rule would refuse

`slip census start-up` counts the units of a compilation database that the start-up rule would refuse IF it were applied
([the rule](../spec/landed/exec/WP-651.md)). It is no verdict. For one move it is no bound: units that the move does not
reach make the count too high, a start-up that it adds makes it too low. Slip is to have this rule: a variable made from
a template is fixed only if just zeroed or if the program demands it (`constexpr`, `constinit`, a `const` integral or
enumeration member with its value in the class). So `int X<T>::m = 3;` is a start, as is a `constructor` function. Else
the front end's word is taken: a start of g++ only (`1.0 / 0.0`) or clang only (`__builtin_sqrt(2.0)`) can be missing.
```bash
git clone --recurse-submodules https://github.com/christopherfretz/slip.git && cd slip && git rev-parse HEAD
KILN_DEFAULT_GCC=/path/to/g++ cargo build --release -p slip_cli --bin slip
./target/release/slip census start-up --db /path/to/compile_commands.json --out census
```
- Slip reads the C++ headers of the g++ in `KILN_DEFAULT_GCC` (else of the newest GCC below `/usr`), not of the g++ in a
  command. With two GCCs, set the more frequent one, and in a copy of the database add `--gcc-install-dir=<dir>` to the
  commands of the other: the output of `dirname $(<that g++> -print-libgcc-file-name)`, as a database runs no shell.
- The build needs git, rustup, a C linker, 4 GB of disk, 8 GB of memory and 25 min of CPU. Keep the clone where it is.
- Read `summary.txt` first; the exit code is 0 even if units failed. It warns of compilers that may take other headers.
  If entries were LEFT OUT or units FAILED, use a copy of the database: remove a wrapper before the compiler and an
  option in the table as `unsupported_flag`; add `-w` for `[-Werror...]`.
- It writes only to `--out`. The same command again goes on after an interrupt and tries FAILED units again. After a
  change of the files give a new `--out`. `-j N` units at once (default: the cores), fewer under a job server
  `--jobserver-auth=fifo:<path>`. A unit took 4 s of a core and 130 MiB, at most 360 MiB (300 units of LLVM and clang).
- Send back the first five numbers of `summary.txt` (units to LEFT OUT) and the commit that `git rev-parse` printed.
