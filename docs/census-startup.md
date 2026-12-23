# How many units the start-up rule would refuse

`slip census start-up` counts the units of a compilation database that the start-up rule would refuse IF it were applied
([the rule](../spec/landed/exec/WP-651.md)). It is no bound for a move: units that this does not reach make it too high,
a start-up that it adds too low. Two classes: refused in any case, or only because of constants that are not declared
so, as `int X<T>::m = 3;` or `int x = 5;`. The second one will fall, but g++ does run some of these.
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
  option in the table as `unsupported_flag`. For `[-Werror...]` add `-Wno-error` last, and `-Wno-error=x` for a
  `-Werror=x` in the command. Not `-w`: it can change what the front end finds constant.
- With GCC the count is known to be too low for four kinds of code, which `summary.txt` lists. One is a default
  argument, as `void h(F f = F(1));` or `void h(int a = g<int>());`: g++ starts what it needs also if no call takes the
  argument.
- It writes only to `--out`. The same command again goes on after an interrupt and tries FAILED units again. After a
  change of the files give a new `--out`. `-j N` units at once (default: the cores), fewer under a job server
  `--jobserver-auth=fifo:<path>`. A unit took 4 s of a core and 130 MiB, at most 360 MiB (300 units of LLVM and clang).
- Send back the first eight numbers of `summary.txt` (units to LEFT OUT) and the commit that `git rev-parse` printed.
  They hold no name. From the line `NAMES FROM YOUR CODE` on, the constants of templates in the second class are named
  (of a test library or your own?). Above it are compilers, headers and kinds of errors. The other files name your code.
