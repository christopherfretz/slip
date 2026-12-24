# Programs for a destination that a read-only header fills already

Not a test suite: programs and scripts behind a measurement. `legacy` moves to `acme`, and `dep/` is read-only.

    SLIP_BINS=main=/path/to/slip OUT=/tmp/dense python3 run.py <label> <table> -b main -s 17,20,23 [-m engine,ladders,ordinary] [-r regex] [-o one,own,both]
    python3 sumb.py <output>      # one line per program: each mode, then the plain rename and what verify says of it
    python3 sum.py <output>       # for runs with -o: how many unrelated movers and how many of the program's own moved

| table | programs |
|---|---|
| `a`, `a2` | both sides declare the same function, variable, class, template; in one file, or in files that no file reads together |
| `b`, `b0` | operators, range-for, structured bindings, `co_await`; in every place an expression can stand; defaulted comparisons |
| `c`, `c_un` | a template of the program against one of the destination |
| `dense`, `moved` | unconstrained `==`, `<<`, `begin`/`end`, `swap`, `to_string` in the destination |
| `pol`, `dpol` | the same with units held back by hand |
| `hdr`, `three`, `coro`, `ctl` | one empty class beside a standard header |

`early/` has programs whose hook is read after the first use of a template, with the value by compiler. `compare-three-way/` has the smallest file that is
refused at C++20 because it includes a standard header that compares pointers with `std::compare_three_way`, with the rows of the refusal.
`run.py` needs `clang++-19`, `g++-13` and `g++-14`. `-o` adds two movers with nothing to do with the program: `one` in the last unit, `own` in a unit of
their own, `both` in a unit of their own whose header the last unit reads too.
