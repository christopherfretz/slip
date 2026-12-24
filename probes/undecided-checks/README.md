# Checks that `slip verify` leaves undecided: one small program per form

Thirteen forms. The last column names a header (libstdc++ 13, or LLVM) that is written this way. In each form a struct moves from `legacy` to `acme`, the image is right, and
`slip verify` (main 7da4ef7ff6) answers `not_verified` because it does not decide one row. Every such row is the same on both sides.
Beside each stands a wrong twin: the same form where the undecided part changes its meaning, so that a rule which decides these rows can be
tested against both. Every wrong twin goes from 7 to 50 with g++ 13 and with clang 19, except `guide-from-constructor`, which does so with g++ 13 only.

    SLIP=/path/to/slip [KILN=/path/to/kiln++] [GCC=/usr/lib/gcc/x86_64-linux-gnu/13] python3 run.py <output directory> [program...]

The command in the database is `g++-13 -std=<standard> --gcc-install-dir=$GCC -c m.cpp`; the option is for the front end only. With `KILN` the
front end's own records for the checks are printed too. The whole output is in `rows/gnu++20.txt` and `rows/gnu++23.txt`; the two standards agree.

| directory | not decided | what it is | the same form in a header |
|---|---|---|---|
| `call-by-argument-lookup` | `substitution/row-unresolved` | an unqualified call that finds nothing | `iterator_concepts.h`, `iter_move` |
| `dereference-missing` | same | `*i` on a type without it | `iterator_concepts.h`, `{ *__t } -> __can_reference` |
| `operator-missing` | same | `t == u` that finds nothing | `concepts`, `__weakly_eq_cmp_with` |
| `operator-function-by-name` | same | `operator<=>(t, u)` that finds nothing | `compare`, `__3way_builtin_ptr_cmp` |
| `no-overload-fits` | same | a qualified call where no candidate fits | LLVM, `to_chars` |
| `member-call-on-non-class` | same | `t.begin()` on a type that is not a class | `iterator_concepts.h`, `__member_begin` |
| `member-type-missing` | same | `typename P::element_type`, not a member | `iterator_concepts.h`, `__has_member_element_type` |
| `member-type-of-non-class` | same | `typename A::value_type` on a type that is not a class | `alloc_traits.h`, `__allocator_like` |
| `abbreviated-member` | `substitution/no-account` | a member function with an `auto` parameter | |
| `guide-from-constructor` | same | the deduction guide made from a constrained constructor | |
| `equality-from-three-way` | same | the `==` that a defaulted `<=>` declares | |
| `plain-lambda` | `substitution/local` | a constrained lambda that is not generic | |
| `alias-parameter-names` | `spelling/decltype` | one alias template used under two parameter names | `ranges_util.h`, `borrowed_subrange_t` |

In the first eight the check has a definite answer (not satisfied) and the front end's record of it is complete (`unaccounted=0 cert=1`).

Not repeated here: a check that stops at a failed requirement and leaves later ones without a row (branch `probes/requirement-after-a-failure`), the
other forms without an account (`probes/satisfaction-no-account`), and the whole headers (`probes/standard-header-checks`).
