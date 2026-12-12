# WP-5134 qualified and unqualified function-template friends

`pattern.cpp` declares one namespace function template `n::f(T)` before the
class template `n::S`. `QUALIFIED` changes the friend spelling from `f(U)` to
`n::f(U)`. Both images compile with Clang 19.

```sh
clang++-19 -std=c++20 -fsyntax-only pattern.cpp
clang++-19 -std=c++20 -DQUALIFIED -fsyntax-only pattern.cpp
```

`observed-rows.txt` records Kiln `231d42a342cfdbf2e7dfa5ca4510b9ea0c37718e`.
The namespace template is declaration 20 in both parses. The friend in
`S` targets a pattern declaration 27 in both parses. The unqualified
pattern reports `first=20`, `entity_key=20`, and `Redeclares(20)`.
The qualified pattern reports `first=27`, `entity_key=27`, and
`NamedPerSpecialization(Some(20))`. Both instantiated friends in
`S<int>` report `first=20` and `entity_key=20`.

For this same-entity pair, both pattern spellings should expose the
namespace template as their entity key. The linked chain head and
off-chain placement should agree with the corresponding binding.
This case uses one earlier declaration, a non-dependent namespace
qualifier, and a friend head independent of `S`'s parameter.

At the previous Slip pin of Kiln `9ab0b8f27`, `control-digests.txt` shows
identical unit keys and digests for the two spellings. `current-digests.txt`
shows changed `n::S` and written friend digests and an extra standalone
pattern friend unit on the qualified side at `231d42a34`. The instantiated
friend unit is identical. The exact Slip assertions in `equal` and `differ`
remain enabled.

`rows.rs` and `digest.rs` are the probe sources. `rows.rs` reads the Kiln AST
through `slip_kiln::snippet`. `digest.rs` prints the units and their digest
keys using Slip's regular walk. Link them against the respective Slip
build's Rust artifacts and pass the path of `pattern.cpp` as their only
argument.
