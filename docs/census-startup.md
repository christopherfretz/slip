# How many units the start-up rule refuses

`slip census start-up` counts the units of a compilation database that are gated:
`slip migrate run` refuses such a unit (`startup_order_unproven`) if a move
reaches it. For one given move the count is neither an upper nor a lower bound.
Units that the move does not reach make it too high. A start-up that the move
itself adds is not in the code before it, which makes the count too low.
The rule counts variables. Functions with `__attribute__((constructor))` or
`__attribute__((destructor))` also run at start-up or exit, and are not counted.

It needs git, rustup, a C linker, 4 GB of disk and about 25 min of CPU to build.

```bash
git clone --recurse-submodules https://github.com/christopherfretz/slip.git
cd slip && git checkout work/651-startup-census && git submodule update --init --recursive
cargo build --release -p slip_cli --bin slip
./target/release/slip census start-up --db /path/to/compile_commands.json --out census
```

- Read the first lines of `summary.txt`: the exit code is 0 even if units failed.
- Do not move or delete the clone after the build, and do not copy the binary alone: it
  reads `kiln/resource` there. To move it, put `kiln/resource` beside it as `resource`.
- It writes only in `--out`. `-j N`: units read at once (default: the cores), fewer
  under a job server. The same command again goes on after an interrupt.
- Per unit 4 s of a core and 130 MiB, 360 MiB at most (300 C++17 units of LLVM and
  clang, loaded machine). Not measured on other code or a whole project.
- The counts hold for the clang levels that `summary.txt` lists (`g++`: 22).
- If a wrapper that Slip does not know stands before the compiler, remove it in a copy.

Send back only the first five numbers of `summary.txt`: units to LEFT OUT.
