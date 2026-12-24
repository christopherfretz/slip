# Programs whose value changes with GCC only

`legacy` moves to `acme` in `m.cpp`; `d.h` is read-only and does not change.

Clang 19 and 22 return 7 before and after the move. GCC 13 and 14 return another value after it,
except for `explicit-twin-*`, which return 7 everywhere. `RESULTS.txt` holds the runs of families
A and B, `RESULTS-C.txt` those of family C.
They compile without an error with all four compilers, at C++17, C++20 and C++23, except
`explicit-plain-call*` after the move with GCC. Those with a `requires` start at C++20.

In families A and B `legacy::E` moves, and `acme` holds a function `hit`. After the move `acme` is
an associated namespace of `E`. `miss` finds nothing, before and after.

## A. A lookup after an operand that failed: 7 -> 50 with GCC

Clang stops at the failed operand. GCC goes on, finds `acme::hit(const K<int> &)`, and
instantiates `K<int>` to look for a conversion. That defines the friend `flag`, and
`__builtin_constant_p(flag(Tag{}))` becomes true: the program reads the instantiation as a value.

| Program | Where the failure is | Where the later lookup is |
|---|---|---|
| `up-alias` | in the alias template `al` | `+ hit(T())`, in the partial specialization that uses `al` |
| `up-alias-wrap` | in the alias template `al` | `+ wrap(T())`; the return type of `wrap` asks for `hit` |
| `up-default` | in a default template argument of `D` | the right operand of a comma |
| `return-type` | in the return type of `g` | the same expression, `miss(T()) + hit(T())` |
| `return-direct` | in the array bound of the return type of `h` | the same expression |
| `default-arg` | in a default template argument of `h` | the same expression |
| `noexcept` | in a `noexcept` in a parameter type of `h` | the same expression |

## B. A later instantiation: 7 -> 9 with GCC

`acme::hit(Any)` is declared after the use, at the second `#include "d.h"`. GCC instantiates the
constexpr function template at the end of the unit and finds it there. Clang instantiates it at the
use. Nothing fails before the lookup. `deleg-class` asks through a partial specialization on
`decltype(void(hit(U())))`, `deleg-alias` through an alias template.

## C. A candidate that needs an explicit constructor: 7 -> 50 with GCC

`k({}, x)` moves into `acme`, where the dependency has another `k`. Its parameter class `X` is
reached from the list only by an explicit constructor. By [over.match.list]/1 and CWG 2856 that
candidate counts, and the call is ambiguous. GCC does that. Clang drops the candidate and selects
the program's own `k`.

| Program | Where the call is | After the move with GCC |
|---|---|---|
| `explicit-constraint` | `if constexpr (requires { ... })` | 50 |
| `explicit-concept` | a concept | 50 |
| `explicit-deduction` | a trailing `decltype` | 50 |
| `explicit-plain-call` | an ordinary call | does not compile |
| `explicit-*-int` | the same four, with `{1}` in place of `{}` | the same |
| `explicit-twin-*` | the same, and the dependency has no `k` | 7 |

## What the front end records for A and B (Kiln 93c1f65b63, C++20, image before the move)

Read from `-fkiln-dump-written-refs -fkiln-written-ref-keys -fkiln-verify-subst-failed`.
`unaccounted` is 0 on every key of all nine.

| Program | Key with the failed row | What it says about the skipped part |
|---|---|---|
| `up-alias` | `alias:al<legacy::E>` | on `partial:X<legacy::E, void>`: `hit` and `+` not reached after the failure |
| `up-alias-wrap` | `alias:al<legacy::E>` | on `partial:X<legacy::E, void>`: `wrap` and `+`; the `hit` in `wrap` is not named |
| `up-default` | `default:D<legacy::E>#1` | on `partial:X<legacy::E, void>`: `hit` |
| `return-type` | `deduce:g...<legacy::E>#signature` | nothing |
| `return-direct` | `deduce:h...<legacy::E>#signature` | nothing |
| `default-arg` | `deduce:h...<legacy::E>#default1` | nothing |
| `noexcept` | `deduce:h...<legacy::E>#deduce` | nothing |
| `deleg-class` | `partial:Y...` | no operand is skipped |
| `deleg-alias` | `alias:al...` | no operand is skipped |

## Run

`run.py` prints the values; `run.py --slip <path of slip>` also runs `slip migrate run
--closed-world` in three modes, applies the patch and prints the values of the result.
`RESULTS.txt` is that output with Slip at 01ba21a98e, clang 19.1.7 and 22.1.8, g++ 13.3.0 and
14.2.0, x86_64.
