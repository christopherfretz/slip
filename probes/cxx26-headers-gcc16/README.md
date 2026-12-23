# The standard headers verified against themselves

Each top-level header of one libstdc++ alone in one unit. The unit is parsed and then verified against a copy of itself. So no finding is a difference: each is something that Slip cannot decide in the header.

| Table | Library | Flags | Headers | Strict | By outcome | Accepted | Refused | Rejected |
|---|---|---|---|---|---|---|---|---|
| `gcc16-cxx26.tsv` | libstdc++ 16.1 | `-std=c++26 -freflection` | 126 | 35 | 0 | **35** | 90 | 1 |
| `gcc16-cxx23.tsv` | libstdc++ 16.1 | `-std=c++23` | 126 | 53 | 5 | **58** | 68 | 0 |
| `gcc13-cxx23.tsv` | libstdc++ 13.3 | `-std=c++23` | 113 | 64 | 7 | **71** | 42 | 0 |

- **Strict**: no finding. **By outcome**: there are findings, and `slip verify` waives all of them (`spec/verify.md` §4, step 5). Both are **accepted**. **Refused**: at least one finding is not waived. **Rejected**: the front end reports an error; that is `<simd>`, which g++ 16.1 compiles.
- Slip: main 3d68afcb99, front end 1.4.0 (pin 93c1f65b6). The compile command names `clang++-19`, so the front end takes clang level 19. GCC 16.1 is selected with `--gcc-toolchain`, GCC 13 with `--gcc-install-dir`.
- The g++ of the same library (16.1.0, 13.3.0) compiles every unit with the same flags.
- A table has one row for each unit: header, what g++ says, what Slip says, the causes of all findings, and the causes that block, which are those that verify names as not waived. Each table also has the row `(none)`, the unit without an include. It is strict in all three and is not counted here.

In the sections below, "it alone blocks" is the number of refused headers that would be accepted if that cause were gone. It is an upper bound: when a construct is supported, what it contains is compared for the first time and can have causes of its own. A cause that blocks no header is waived wherever it occurs in the list. `digest.operands.names.unclaimed` is no cause of a finding but a counter that must be 0 for an acceptance by outcome.

## libstdc++ 16.1, C++26 with reflection

| Cause | Headers with it | Refused headers it blocks | It alone blocks |
|---|---|---|---|
| `unsupported kiln/var-template-ctad-undeduced` | 76 | 76 | 6 |
| `unsupported TypeView/VariableArray` | 70 | 70 | 0 |
| `unaccounted substitution/row-unresolved` | 60 | 60 | 0 |
| `unaccounted substitution/no-account` | 25 | 25 | 0 |
| `unsupported ExprKind/CXXReflectExpr` | 15 | 15 | 13 |
| `undeclared_local` | 7 | 7 | 0 |
| `unaccounted spelling/decltype` | 6 | 6 | 0 |
| `digest.operands.names.unclaimed` | - | 6 | 0 |
| `unaccounted spelling/profile` | 4 | 4 | 0 |
| `unaccounted substitution/unaccounted` | 66 | 0 | 0 |
| `unaccounted substitution/unkeyed` | 42 | 0 | 0 |

Blocked by one cause alone:

- `unsupported ExprKind/CXXReflectExpr` (13): `bit`, `charconv`, `compare`, `concepts`, `contracts`, `exception`, `numbers`, `ratio`, `shared_mutex`, `stdbit.h`, `stdckdint.h`, `type_traits`, `typeindex`
- `unsupported kiln/var-template-ctad-undeduced` (6): `any`, `atomic`, `latch`, `semaphore`, `stdatomic.h`, `utility`

Without `VariableArray` and `var-template-ctad-undeduced`, 17 of the 90 refused headers have no blocking cause left; without `CXXReflectExpr` as well, 30; without `row-unresolved` as well, 62.

## libstdc++ 16.1, C++23

| Cause | Headers with it | Refused headers it blocks | It alone blocks |
|---|---|---|---|
| `unsupported TypeView/VariableArray` | 67 | 67 | 18 |
| `unaccounted substitution/row-unresolved` | 50 | 50 | 1 |
| `unaccounted substitution/no-account` | 25 | 25 | 0 |
| `unaccounted operands/unclaimed-name` | 6 | 6 | 0 |
| `unaccounted spelling/decltype` | 6 | 6 | 0 |
| `undeclared_local` | 6 | 6 | 0 |
| `digest.operands.names.unclaimed` | - | 6 | 0 |
| `unsupported kiln/var-template-ctad-undeduced` | 1 | 1 | 0 |
| `unaccounted substitution/unaccounted` | 56 | 0 | 0 |
| `unaccounted substitution/unkeyed` | 42 | 0 | 0 |

Blocked by one cause alone:

- `unsupported TypeView/VariableArray` (18): `algorithm`, `array`, `cmath`, `deque`, `expected`, `forward_list`, `list`, `map`, `math.h`, `mutex`, `numeric`, `optional`, `scoped_allocator`, `set`, `span`, `tuple`, `valarray`, `variant`
- `unaccounted substitution/row-unresolved` (1): `coroutine`

Accepted by outcome (5): `atomic`, `latch`, `semaphore`, `shared_mutex`, `stdatomic.h`

Without `VariableArray` and `row-unresolved`, 42 of the 68 refused headers have no blocking cause left; without `no-account` as well, 61.

## libstdc++ 13.3, C++23

| Cause | Headers with it | Refused headers it blocks | It alone blocks |
|---|---|---|---|
| `unaccounted substitution/row-unresolved` | 42 | 42 | 42 |
| `unaccounted substitution/unaccounted` | 49 | 0 | 0 |
| `unaccounted substitution/unkeyed` | 11 | 0 | 0 |

Blocked by one cause alone:

- `unaccounted substitution/row-unresolved` (42): `barrier`, `bitset`, `ccomplex`, `chrono`, `codecvt`, `complex`, `complex.h`, `condition_variable`, `coroutine`, `ctgmath`, `execution`, `filesystem`, `format`, `fstream`, `functional`, `future`, `iomanip`, `ios`, `iostream`, `istream`, `iterator`, `locale`, `memory`, `memory_resource`, `ostream`, `queue`, `random`, `ranges`, `regex`, `spanstream`, `sstream`, `stacktrace`, `stdexcept`, `stop_token`, `streambuf`, `string`, `string_view`, `syncstream`, `system_error`, `tgmath.h`, `thread`, `vector`

Accepted by outcome (7): `map`, `mutex`, `semaphore`, `set`, `shared_mutex`, `unordered_map`, `unordered_set`

## Small programs

Four programs without a library, each with one cause (`programs/`). What main says, the same at C++20 and C++23:

| Program | Cause | Level 19 | Level 22 |
|---|---|---|---|
| `failed_lookup.cpp` | `substitution/row-unresolved` | refused | refused |
| `member_in_requires.cpp` | `substitution/unaccounted` | by outcome | by outcome |
| `decltype_in_alias.cpp` | `spelling/decltype` | strict | refused |
| `variable_array.cpp` | `TypeView/VariableArray` | refused | refused |

Level 22 is what the front end takes when the compile command names g++ (here g++-13). clang++ 19 and g++ 13 compile all four at both standards.

## The limit of listed findings

The causes are those of the findings that a report lists, so all findings have to be listed. At C++26 `<vector>` alone has 21299. With `--findings 1000`, 74 rows of that table show `kiln/var-template-ctad-undeduced` as their only cause; with all findings listed it is 2.

## To repeat

One table takes about two minutes with `-j 4`. The counts go to standard error.

    python3 run.py --slip <slip> --work <scratch folder> -j 4 --gxx <g++ 16.1> --gcc-prefix <prefix of GCC 16.1> > gcc16-cxx26.tsv
    python3 run.py --slip <slip> --work <scratch folder> -j 4 --gxx <g++ 16.1> --gcc-prefix <prefix of GCC 16.1> --flags=-std=c++23 > gcc16-cxx23.tsv
    python3 run.py --slip <slip> --work <scratch folder> -j 4 --gxx g++-13 --gcc-install-dir <prefix>/lib/gcc/x86_64-linux-gnu/13 --flags=-std=c++23 > gcc13-cxx23.tsv

Header names after the options run only those, and a name that ends in `.cpp` is run as a program: `--compiler g++-13 --flags=-std=c++23 programs/*.cpp`.
