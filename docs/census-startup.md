# How many units the start-up rule would refuse

`slip census start-up` counts the units of a compilation database that the start-up rule would refuse IF it were applied
([the rule](../spec/landed/exec/WP-651.md)). It is not a verdict of any run. For one move it is no bound: units that the
move does not reach make the count too high, a start-up that it adds makes it too low.
```bash
git clone --recurse-submodules https://github.com/christopherfretz/slip.git && cd slip
KILN_DEFAULT_GCC=/path/to/g++ cargo build --release -p slip_cli --bin slip
./target/release/slip census start-up --db /path/to/compile_commands.json --out census
```
- Slip reads the C++ headers of the g++ in `KILN_DEFAULT_GCC`, or without it those of the newest GCC below `/usr`; the
  g++ that a command names is not followed until the front end does that. If the commands name two GCCs, set the more
  frequent one, and in a copy of the database add `--gcc-install-dir=<dir>` to the commands of the other. `<dir>` is
  what `dirname $(<that g++> -print-libgcc-file-name)` prints: the directory itself, a database runs no shell.
- The build needs git, rustup, a C linker, 4 GB of disk, 8 GB of memory and 25 min of CPU. Do not move or delete the
  clone after it: the program reads `kiln/resource` there.
- Read `summary.txt` first; the exit code is 0 even if units failed. It lists the C++ headers that were read
  and warns of a compiler that may take others. If entries were LEFT OUT or units FAILED, use a copy of the database:
  remove a wrapper before the compiler and an option in the table as `unsupported_flag`; add `-w` for `[-Werror...]`.
- The same command again goes on after an interrupt, and tries the FAILED units again. A changed or generated file does
  not change an answer that is there; after such a change give a new `--out`. Nothing is written elsewhere.
- `-j N` units at once (default: the cores), fewer under a job server `--jobserver-auth=fifo:<path>`. A unit took 4 s
  of a core and 130 MiB, at most 360 MiB (300 C++17 units of LLVM and clang on a loaded machine).
- Send back only the first five numbers of `summary.txt`: units to LEFT OUT.
