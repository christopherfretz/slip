# An equal `unaccounted` number on two different constraint checks

`before.cpp` is a source file. `after.cpp` is what a migration of namespace
`legacy` to `acme` makes of it. In both the check `C<E>` is satisfied and `hit`
fails in it. After the move, argument-dependent lookup also considers
`acme::hit(const K<int>&)`, and rejecting it instantiates `K<int>` at line 10
instead of line 13. So `St<int>::v` is instantiated before `St<long>::v`, and
starts first.

| | `before.cpp` | `after.cpp` |
|---|---|---|
| clang++-19 and g++-14, C++20 and C++23: exit value | 7 | 50 |
| row of `hit` | `(unresolved)`, `routes=none` | `(unresolved)`, `routes=adl-ns(acme@7:11->acme::hit@7:22)` |
| record of `C<E>` | `rows=3 unaccounted=1 cert=0` | `rows=3 unaccounted=1 cert=0` |
| `unaccounted-misses` | 1 | 1 |
| `root[0]` | `!empty<legacy::E>()` | `!empty<acme::E>()` |
| `root[1]` | `!requires (legacy::E t) { }` | `!requires (acme::E t) { }` |

Front end: pin 93c1f65b6 (1.4.0). `before.records.txt` and `after.records.txt`
hold the lines of the check, from

    kiln++ -std=c++20 -fclang-compat=19 -fsyntax-only -fkiln-written-ref-keys \
        -fkiln-dump-written-refs before.cpp

They are the same at `-fclang-compat=22` and with `-std=c++23`.

Without `!empty<T>() && ` in `C` the values are the same, 7 and 50, and the
number goes from 0 to 1.

## Questions

1. Do the roots differ as you expect? Here they do not: no slot is `Failed` or
   `NotReached` in either image, and slot by slot they differ only in the
   renamed namespace. The number is one miss in both images, not a skipped
   atom in one of them. Is it right that the instantiation of `K<int>` adds no
   miss of its own to a check that `empty<T>()` has already charged?
2. What would an accessor for the identity of the misses take: for one check,
   the list of what was charged and left out, by entity or key, comparable
   between two images?
3. The routes of the unresolved row do tell the two images apart, and by
   spec/ast.md 18.16.1 a complete set of a failed call lists every non-member
   candidate that the lookup found. If two images have the same arguments, the
   same roots and the same complete routes on every unresolved row of a check,
   can that failed lookup still have instantiated something else in one of
   them?
