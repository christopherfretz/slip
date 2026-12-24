# A range-for in a read-only template, and an `operator!=` declared after it

Two programs whose published image returns another value with one compiler. `slip migrate run --from legacy --to acme`,
`src/dep` read-only, everything else owned, closed world. Ordinary mode, `--site-ladders` and `--judged-control` publish
the same image at C++17, C++20 and C++23. Values at -O0 and -O2 are equal.

| Program | What moves | clang++ 19, 22 before -> after | g++ 13, 14 before -> after |
|---|---|---|---|
| `1-operator-moves` | the owned `legacy::operator!=(other::It, other::It)` | 3 -> 3 | 7 -> 3 |
| `2-caller-moves` | the owned `legacy::run`, which calls the read-only `legacy::fn` | 7 -> 3 | 7 -> 7 |

In both, `operator!=` in `legacy` is declared after the template that has the loop, and `legacy` is not associated with
`other::It`, so by the standard the lookup of the loop's `!=` does not find it. `other::operator!=(It, Any)` is viable and
ends the loop one element early.

- Program 1: g++ looks a range-for's `!=` up at the instantiation. A written-out loop gives 3 with g++ too
  (`compilers.cpp`: g++ prints `range-for 7 written-out 3`, clang++ prints 3 and 3).
- Program 2: `fn` has a deduced return type. clang++ then looks from the scope of the call: with the caller in `legacy` it
  finds the operator, with the caller in `acme` it does not.
