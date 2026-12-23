# An `asm` statement that starts a function: published although the exit changes

`before/` is a program in which a function template writes the address of a function
into `.init_array` with `asm`. That function then runs before `main`, although no
declaration says so. `before/dep/d.h` is read-only.

The move of `legacy` to `acme` lets the call of `hit` meet `acme::hit(const B&, C<int>)`.
The call still chooses the same function. But for the attempt the compiler
instantiates `C<int>` and with it asks for `reg<int>`, now before `reg<long>`. The two
functions `f1` and `f3` can then run in the other order, and `main` returns another
value.

`published.patch` is what `slip migrate run` publishes. It is the same patch in all
twelve runs: C++17, C++20 and C++23, with and without `--site-ladders`, with two builds
of Slip: main ed4c90c1aa, and the branch of WP-631 part B at 9c46ba0f22, which refuses
instantiated variables whose start-up order is unproven. Part B publishes it too,
because no instantiated variable starts here.

Exit status before and after, the same at all three standards:

| compiler | `-O0` | `-O2` |
|---|---|---|
| g++ 14.2.0 | 13 -> 7 | 13 -> 13 |
| clang++ 19.1.7 | 13 -> 13 | 13 -> 13 |

So of these four builds only g++ without optimisation changes the program. x86-64 only
(`.quad`, `%c0`).

`sh run.sh <slip> [<new work dir>]` runs the move and prints these values. `CXX_LIST`
and `STD_LIST` choose other compilers and standards. No fix is proposed here.
