# A failed argument-dependent lookup in a destination that a dependency opens too

`legacy` moves to `acme`. A read-only header already opens `acme`. Overload
resolution of `json::Value v(r)` deduces `json::Value::Value(const T &)` with
`T = legacy::Ref`; its default template argument calls `toJSON` with a
`const Ref &`, which finds the template of `json` and no candidate for `Ref`. The
deduction fails before the move and after it, and the program returns 35 both
times. `slip verify` reads the attempt as changed, so `--judged-control` and
`--site-ladders` publish nothing.

`run.sh <slip binary> <standard> <form>` runs the three modes. The forms are the
content of the read-only header `dep/d.h`: a comment, `namespace acme { }`, or
`namespace acme { struct Z; }`.

## Ends

Slip `22edb9cda`, front end `93c1f65b6`, C++17, C++20 and C++23 alike. The value
is 35 before the move with clang++ 19 and g++ 13.

| read-only header | ordinary | `--site-ladders` | `--judged-control` |
|---|---|---|---|
| comment | published, 35 | published, 35 | published, 35 |
| empty opening | published, 35 | `reader_not_accepted`, nothing published | `rejected`, nothing published |
| opening with one member | published, 35 | `reader_not_accepted`, nothing published | `rejected`, nothing published |

## What is known of the cause (no cure tried)

In a run of a library with the same constructor, the only field of the attempt's
record that differs is the associated namespace of the failed lookup: the old
root's mapped key before, the new root's unmapped key after. The digest
writes such a namespace with its own key (`scope` in
`crates/slip_digest/src/subst/attempt.rs`), and a namespace counts as owned only
if every opening of it is owned (`decide_owned` in
`crates/slip_digest/src/owned.rs`). So the entry is `legacy` under the mapping
before the move, and after it `acme` outside the mapping, as the read-only
header opens it too.

An attempt whose lookup does find a candidate that the dependency's part of
`acme` holds is a real change and must stay refused.
