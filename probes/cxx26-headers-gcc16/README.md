# The standard headers verified against themselves

Each top-level header of one libstdc++ alone in one unit. The unit is parsed and then verified against a copy of itself. So no finding is a difference: each is something that Slip cannot decide in the header.

| Table | Library | Flags | Headers | Verified |
|---|---|---|---|---|
| `gcc16-cxx26.tsv` | libstdc++ 16.1 | `-std=c++26 -freflection` | 126 | 35 |
| `gcc16-cxx23.tsv` | libstdc++ 16.1 | `-std=c++23` | 126 | 53 |
| `gcc13-cxx23.tsv` | libstdc++ 13.3 | `-std=c++23` | 113 | 64 |

- Slip: main 3d68afcb99, front end 1.4.0 (pin 93c1f65b6). The compile command names `clang++-19`, so the front end takes clang level 19. GCC 16.1 is selected with `--gcc-toolchain`, GCC 13 with `--gcc-install-dir`.
- The g++ of the same library (16.1.0, 13.3.0) compiles every unit with the same flags.
- A table has one row for each unit: header, what g++ says, Slip's verdict, and the causes. Each table also has the row `(none)`, the unit without an include. It verifies in all three and is not counted below.

"Headers with no other cause" is what removing that cause alone could verify at most. It is an upper bound: when a construct is supported, what it contains is compared for the first time and can have causes of its own.

## libstdc++ 16.1, C++26 with reflection

126 headers: 35 verified, 90 not verified, 1 rejected by the front end (`<simd>`).

| Cause | Headers with it | Headers with no other cause |
|---|---|---|
| `unsupported kiln/var-template-ctad-undeduced` | 76 | 2 |
| `unsupported TypeView/VariableArray` | 70 | 0 |
| `unaccounted substitution/unaccounted` | 66 | 0 |
| `unaccounted substitution/row-unresolved` | 60 | 0 |
| `unaccounted substitution/unkeyed` | 42 | 0 |
| `unaccounted substitution/no-account` | 25 | 0 |
| `unsupported ExprKind/CXXReflectExpr` | 15 | 12 |
| `undeclared_local` | 7 | 0 |
| `unaccounted spelling/decltype` | 6 | 0 |
| `unaccounted spelling/profile` | 4 | 0 |

No other cause:

- `unsupported ExprKind/CXXReflectExpr`: `bit`, `charconv`, `compare`, `concepts`, `contracts`, `exception`, `numbers`, `ratio`, `stdbit.h`, `stdckdint.h`, `type_traits`, `typeindex`
- `unsupported kiln/var-template-ctad-undeduced`: `any`, `utility`

The two causes `kiln/var-template-ctad-undeduced` and `TypeView/VariableArray` come together in 70 headers. Without `ExprKind/CXXReflectExpr` and these two, 24 headers have no cause left.

## libstdc++ 16.1, C++23

126 headers: 53 verified, 73 not verified, 0 rejected by the front end.

| Cause | Headers with it | Headers with no other cause |
|---|---|---|
| `unsupported TypeView/VariableArray` | 67 | 17 |
| `unaccounted substitution/unaccounted` | 56 | 3 |
| `unaccounted substitution/row-unresolved` | 50 | 0 |
| `unaccounted substitution/unkeyed` | 42 | 0 |
| `unaccounted substitution/no-account` | 25 | 0 |
| `unaccounted operands/unclaimed-name` | 6 | 0 |
| `unaccounted spelling/decltype` | 6 | 0 |
| `undeclared_local` | 6 | 0 |
| `unsupported kiln/var-template-ctad-undeduced` | 1 | 0 |

No other cause:

- `unsupported TypeView/VariableArray`: `algorithm`, `array`, `cmath`, `deque`, `expected`, `forward_list`, `list`, `map`, `math.h`, `numeric`, `optional`, `scoped_allocator`, `set`, `span`, `tuple`, `valarray`, `variant`
- `unaccounted substitution/unaccounted`: `atomic`, `latch`, `stdatomic.h`

Without `TypeView/VariableArray` and `substitution/unaccounted`, 20 headers have no cause left; without `substitution/row-unresolved` as well, 31.

## libstdc++ 13.3, C++23

113 headers: 64 verified, 49 not verified, 0 rejected by the front end.

| Cause | Headers with it | Headers with no other cause |
|---|---|---|
| `unaccounted substitution/unaccounted` | 49 | 4 |
| `unaccounted substitution/row-unresolved` | 42 | 0 |
| `unaccounted substitution/unkeyed` | 11 | 0 |

No other cause:

- `unaccounted substitution/unaccounted`: `map`, `set`, `unordered_map`, `unordered_set`

There is no `unsupported` cause. `substitution/unaccounted` is in every header that does not verify. Without it and `substitution/row-unresolved`, 38 headers have no cause left; without `substitution/unkeyed` as well, all 49.

## The limit of listed findings

The causes are those of the findings that a report lists, so all findings have to be listed. At C++26 `<vector>` alone has 21299. With `--findings 1000`, 74 rows of that table show `kiln/var-template-ctad-undeduced` as their only cause; with all findings listed it is 2. The verdicts are the same.

## To repeat

One table takes about two minutes with `-j 4`. The counts go to standard error.

    python3 run.py --slip <slip> --work <scratch folder> -j 4 --gxx <g++ 16.1> --gcc-prefix <prefix of GCC 16.1> > gcc16-cxx26.tsv
    python3 run.py --slip <slip> --work <scratch folder> -j 4 --gxx <g++ 16.1> --gcc-prefix <prefix of GCC 16.1> --flags=-std=c++23 > gcc16-cxx23.tsv
    python3 run.py --slip <slip> --work <scratch folder> -j 4 --gxx g++-13 --gcc-install-dir <prefix>/lib/gcc/x86_64-linux-gnu/13 --flags=-std=c++23 > gcc13-cxx23.tsv

Header names after the options run only those.
