# `{}` against a class with an explicit default constructor

clang++ 19 and g++ 14 give these programs two meanings. The question: for `k({}, 0)` with `k(X, int)` and `k(Y, int)`, where `X` has
`explicit constexpr X() {}` and `Y` is an empty aggregate, is `k(X, int)` a viable candidate?

- g++ counts it, so the call is ambiguous.
- clang++ does not, so the call selects `k(Y, int)`.

[over.match.list], [over.ics.list] and CWG 2856 look like the relevant text. It was not at hand here, so no answer is claimed.

| program | what it shows |
|---|---|
| `plain_call.cpp` | the call itself: g++ refuses it, clang++ returns 2 |
| `requires_call.cpp` | the silent form: `requires { k({}, x); }` is false in g++ and true in clang++ |
| `req_bound.before.cpp`, `req_bound.after.cpp` | a namespace move that brings `k(X, int)` into the lookup: 7 before; after it 7 with clang++, 50 with g++ |
| `sfi_bound.before.cpp`, `sfi_bound.after.cpp` | the same with `decltype` in place of `requires`, from C++17 |

`run.sh` compiles and runs them all; `expected.txt` has its output with clang++ 19 and g++ 14.2.
