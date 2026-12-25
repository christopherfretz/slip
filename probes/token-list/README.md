# A token list that fills an enum and a switch

A right program that the judged engine holds back. No wrong image.

- `own/kinds.def` fills an unscoped enum in `own/kinds.h` and is included again
  in the `switch` of `own/spell.cpp`.
- `dep/dep.h` is read-only and declares that enum in the old namespace, so the
  enum stays.
- `own/u0.cpp` writes `tok::kb` inside `namespace legacy`.

Value 9 before the move, with clang++ 19 and g++ 13 at C++20.

On main 778508034c, `migrate run --from legacy --to acme --owned own --readonly dep
--closed-world --placement-assumptions`:

| mode | end | value after |
|---|---|---|
| `--judged-control --judge-rounds 40` | `base_verified`, nothing published | - |
| `--site-ladders --judge-rounds 20` | published | 9 |
| ordinary | published | 9 |

Cause, traced on a variant of this program: the plan writes
`TOK(::legacy::tok::ka)` in the list file. That is right in the `switch` and an
error in the enum, where the same text is the declarator. With the enum broken,
the right edits elsewhere fail too. The one trial of the original texts then
takes back all refused places together, and the other sources no longer find
`tok::kb`.

Not seen in a run over a real library. Idea, not tried: take back the text of the
list file alone.
