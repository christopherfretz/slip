# The variables of expansion statements that no statement declares

Counted over `tests/conformance/**/*.cpp` of Kiln at `93c1f65b6392b0d61a0a34985214c20b509a14d5`, the pin of Slip's main
`48cf25e600`. A row is a variable that has an initialiser in the arena while no statement, and no other body that a unit
of the digest writes, declares it.

- `variables.tsv`: file, line of the variable, its name, whether an instantiation made it, the standard of the run, how
  many there are at that place. The rows add up to 137.
- `files.tsv`: all 10,534 programs, each with the standards it was counted at; `-` is a program that was not counted
  because it did not parse in our runs.

**137 is not a number of different variables.** Each program was parsed at C++17 and at C++23 without its own `args`,
and one that parsed at neither was parsed again at C++20 and at C++26 with them. The rows are 51 at C++17, 70 at C++23 and
16 at C++26, and each of the 51 is there at C++23 as well: 86 different variables, at 80 places (line, name, instantiated
or not) in 23 files. Compare one standard per program.

**Programs left out.** 6,174 programs parsed and are counted. Of the 97 that have an expansion statement, 28 are not:
22 expect a compile error, and 6 use GCC 16.1's library, which our runs did not have:
`expr.const/immediate-invocation-nested-void-reflection`, `meta.reflection.annotation/explicit-specialization-run`,
`stmt.expand/consteval-only-element-lambda`, `stmt.expand/consteval-only-element-run`, `stmt.expand/constexpr-destructuring-in-template`,
`stmt.expand/reflection-info-range-run`.

By name: `__end` 112, the extra `__iter` 23, the `__u` of an attempt that was given up 2 (in all runs together).

Compiled as `clang++-19`: compatibility level 19.
