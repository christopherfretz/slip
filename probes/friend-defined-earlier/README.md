# A friend that a rejected candidate defines earlier

`before.cpp` is a source file. `after.cpp` is what a migration of namespace
`legacy` to `acme` makes of it. `touch(E{})` picks `::touch(...)` in both. After
the move, argument-dependent lookup also finds `acme::touch(const K<int>&)`, and
rejecting it instantiates `K<int>` at line 10 instead of line 13. That defines
the friend `flag(Tag)`, so the `__builtin_constant_p` of line 12 is 1 instead
of 0, and `pf` points to another function.

`pf` is constant-initialized: no code runs at start-up in either image, so a
comparison of the start-up order says nothing about this program. No concept,
no failed lookup and no `unaccounted` number is involved.

| | `before.cpp` | `after.cpp` |
|---|---|---|
| clang++ 19, g++ 13, g++ 14; C++11, 14, 17, 20 and 23; -O0 and -O2: exit value | 7 | 50 |
| row of `touch` | `touch@4:5`, `routes=ord(::->touch@4:5)` | the same |

The two records are equal as sets of lines once `legacy` is replaced by `acme`
and positions are left out, at `-fclang-compat=19` and 22 and C++17, 20 and 23.
Front end: pin 93c1f65b6 (1.4.0). `before.records.txt` and `after.records.txt`
come from

    kiln++ -std=c++20 -fclang-compat=19 -w -fsyntax-only -fkiln-written-ref-keys \
        -fkiln-dump-written-refs before.cpp

## What Slip does with it (C++17, 20 and 23 alike)

| | verdict |
|---|---|
| `slip verify` of the two trees, main 3d68afcb99 | verified, nothing waived |
| `slip migrate run`, main, ordinary and with `--site-ladders` | publishes the image that returns 50 |
| the control engine in development (1165b382e9, 2e28cae55b), ordinary, ladders and judged control | publishes the image that returns 50 |
| main with the first part of WP-631 (f869827349, in review), ordinary and with `--site-ladders` | refuses the image: `effects/injected-friend`, not placed |

That refusal does not look at the value: it also refuses the same move when both
functions return 7.

The same happens when line 12 is a lambda with the init-capture
`[x = __builtin_constant_p(flag(Tag{}))]`. Where the value is part of a
constant that the front end evaluates and records (a `constexpr` variable, an
array bound, an enumerator, a `case` label, an `if constexpr`), Slip refuses
the image.

## Question

Can the record show that `flag` was defined at line 12 in one image and not in
the other: either the value of a `__builtin_constant_p` whose initializer is not
recorded as a constant, or the place at which the instantiation of `K<int>`
defined the friend?
