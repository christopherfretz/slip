# A rejected candidate of a call that resolves

`before.cpp` is a source file. `after.cpp` is what a migration of namespace
`legacy` to `acme` makes of it. `touch(E{})` picks `::touch(...)` in both. After
the move, argument-dependent lookup also finds `acme::touch(const K<int>&)`, and
rejecting it instantiates `K<int>` at line 9 instead of line 13. So
`St<int>::v` is instantiated before `St<long>::v`, and starts first.

No concept, no failed lookup and no `unaccounted` number is involved, and the
program is valid from C++11 on.

| | `before.cpp` | `after.cpp` |
|---|---|---|
| clang++ 19, g++ 13, g++ 14; C++11, 14, 17, 20 and 23: exit value | 7 | 50 |
| row of `touch` | `touch@5:5`, `routes=ord(::->touch@5:5)` | the same |
| rows of `K<int>` and `St<int>` | present | the same |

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
| `slip migrate run`, main, ordinary | publishes the image that returns 50 |
| the same with `--site-ladders` | publishes the image that returns 50 |
| the control engine in development (1165b382e9, 2e28cae55b), ordinary, ladders and judged control | publishes the image that returns 50 |
| the engine with the start-up order comparison of WP-631 | nothing published, `startup_order_unproven` |

If line 13 (`int z = sizeof(K<int>);`) is left out, the values and the verdicts
are the same, although the rows of `K<int>` are then in the second record only.

## Question

For a call that resolves, can the record name what overload resolution looked at
and rejected: the candidates that argument-dependent lookup added and that were
not chosen, or, more directly, what rejecting them instantiated?
