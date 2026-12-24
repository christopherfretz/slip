# A defaulted comparison whose member has no exact operator of its own

Namespace `legacy` moves to `acme`. `own/` is owned, `dep/` is read-only and already holds an unconstrained
`operator==`. The member `M` converts to int, so the defaulted `==` of `S` compares two ints before the move and calls
`acme::operator==` after it. Nothing is written at that place.

Main daaebf90b6, C++20 and C++23. Value 2 before (clang++ 19, g++ 13, g++ 14).

| Mode | End | Value of the image |
|---|---|---|
| `--judged-control --judge-rounds 40` | `rejected` | nothing published |
| `--site-ladders --judge-rounds 20` | `reader_not_accepted` | nothing published |
| ordinary | `refusal_free` | **1** with all three compilers |

    slip migrate run --db compile_commands.json --from legacy --to acme --owned own --readonly dep --closed-world \
        --store store --summary summary --patch patch --relative-to own [mode]
