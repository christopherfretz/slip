# The headers of libstdc++ 16.1 at C++26 with reflection

Each top-level header of GCC 16.1's libstdc++ (126, and one row `(none)` without an include) alone in one unit, at `-std=c++26 -freflection`. The unit is parsed and then verified against a copy of itself. So no finding is a difference: each is something that Slip cannot decide in the header.

- Slip: main 3d68afcb99, front end 1.4.0 (pin 93c1f65b6). The compile command names `clang++-19`, so the front end takes clang level 19, with GCC 16.1's headers through `--gcc-toolchain`.
- g++ 16.1.0 compiles all 127 units with the same flags.

`table.tsv` has one row for each unit: header, what g++ says, Slip's verdict, and the causes.

| Verdict | Rows |
|---|---|
| verified | 36 (35 headers and `(none)`) |
| not verified | 90 |
| rejected by the front end | 1 (`<simd>`) |

The 90 rows by their `unsupported` causes. Each row has at least one:

| Causes | Rows |
|---|---|
| `kiln/var-template-ctad-undeduced` and `TypeView/VariableArray` | 69 |
| `ExprKind/CXXReflectExpr` | 14 |
| `kiln/var-template-ctad-undeduced` | 6 |
| all three | 1 (`<meta>`) |

Rows that have a cause, alone or with others:

| Cause | Rows |
|---|---|
| `unsupported kiln/var-template-ctad-undeduced` | 76 |
| `unsupported TypeView/VariableArray` | 70 |
| `unaccounted substitution/unaccounted` | 66 |
| `unaccounted substitution/row-unresolved` | 60 |
| `unaccounted substitution/unkeyed` | 42 |
| `unaccounted substitution/no-account` | 25 |
| `unsupported ExprKind/CXXReflectExpr` | 15 |
| `undeclared_local` | 7 |
| `unaccounted spelling/decltype` | 6 |
| `unaccounted spelling/profile` | 4 |

Which causes a report shows depends on the limit of listed findings: `<vector>` alone has 21299. With `--findings 1000`, 74 rows show `kiln/var-template-ctad-undeduced` as their only cause; with all findings listed it is 2. The table was made with all of them listed. The verdicts are the same with both limits.

To repeat (about two minutes with `-j 4`; the counts go to standard error):

    python3 run.py --slip <slip> --gcc-prefix <prefix of GCC 16.1> --work <scratch folder> -j 4 > table.tsv

Header names after the options run only those.
