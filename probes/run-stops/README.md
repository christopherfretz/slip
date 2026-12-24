# Declarations that stop a whole run

`legacy` moves to `acme`. `own/` is owned, `dep/` is read-only. Beside each program the run has an
unrelated owned file `zz.cpp`. Measured with `slip migrate run --closed-world`; `RESULTS.txt` has the
judged engine at C++17 and C++23. No published image changes a value. A program that lists only
`zz.cpp`, or nothing, is the loss.

| Programs | What | The judged engine |
|---|---|---|
| `1a`, `1b`, `1c` | a tuple-like structured binding at namespace scope | exit 1, `unit_unknown`: nothing for any file |
| `1d` to `1f` | the binding `static`, of a plain struct, in a function | published |
| `2a` to `2h`, `2j` | an elaborated class specifier outside its namespace | published |
| `2i`, `2k` | the same, and it is the only declaration of the class it names | exit 1, `unit_unknown`: nothing for any file |
| `2l`, `2m` | a function with C linkage, declared again in a block of a function of another namespace | exit 1, `unit_unknown`: nothing for any file |
| `2n`, `2p` | the same in the same namespace; a function of `legacy` | published |
| `5a`, `5b`, `5h` | a block-scope `extern` declaration that no other text declares; `S s();` | exit 3, internal error "reported movers ... covered by final writes": nothing for any file |
| `5c`, `5d`, `5e` | the same, and another owned file has the definition | published |
| `3a` | one shared directive, a nested namespace of each reader | published |
| `3b`, `3c` | one shared directive, each reader sees another namespace | nothing |
| `3d` | one shared `using namespace legacy;`, one reader has only a dependency's part of it | nothing; the ladder loop publishes the header and `zz.cpp` |
| `4a`, `4c`, `4e` | a namespace alias of the root, or of a dependency's nested namespace | nothing |
| `4b`, `4d` | the alias in the dependency; a type alias | published |
