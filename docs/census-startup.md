# How many units the start-up rule refuses

`slip census start-up` counts the units of a compilation database that are gated:
`slip migrate run` refuses such a unit (`startup_order_unproven`) if a move
reaches it. For one given move the count is neither an upper nor a lower bound.
Units that the move does not reach make it too high. A start-up that the move
itself adds is not in the code before it, which makes the count too low.

```bash
git clone --recurse-submodules https://github.com/christopherfretz/slip.git
cd slip
git checkout work/651-startup-census && git submodule update --init --recursive
cargo build --release -p slip_cli --bin slip      # Rust 1.95, by rustup
./target/release/slip census start-up --db /path/to/compile_commands.json --out census
```

- It writes only in `--out`. `-j N`: units read at once (default: the cores).
- Time and memory on a large code base are NOT MEASURED yet. `summary.txt` gives them.
- The counts hold for the clang levels that `summary.txt` lists (`g++`: 22).
- After an interrupt, give the same command: a unit that was counted is not read again.
- No option names the compiler: any name is read as GCC or clang. If a wrapper that
  Slip does not know stands before it, remove the word in a copy of the database.

Send back only the first five numbers of `summary.txt`: units to LEFT OUT.
