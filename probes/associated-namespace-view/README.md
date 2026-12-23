# The associated namespace of a failed lookup, when a dependency opens the destination

A read-only header already opens the namespace the code moves to. A lookup by
argument-dependent lookup in a failed substitution then gets a different key
before and after the move, although nothing about the lookup changed: the
associated namespace is written from the namespace's own point of view, not from
that of the class that brings it. Six right programs are refused by `slip verify`
and by the site ladders for it (two of them also for a real difference, below).

Slip at 3d68afcb99 (main), Kiln pin 93c1f65b6. The namespace `legacy` moves to
`acme`; `dep/` is read-only, `before/` is owned.

## Programs

Each directory holds `dep/d.h`, `before/m.cpp` and `after/m.cpp`.

| Directory | Lookup that fails | What the header opens |
|---|---|---|
| `concept` (the smallest) | `t == t` in a requires-expression | `acme`, empty |
| `partial-eq-empty` | `T() == T()` in a partial specialization's arguments | `acme`, empty |
| `partial-eq-both` | the same | `legacy` and `acme`, both empty |
| `partial-eq-candidate` | the same | `acme` with an `operator==` that does not fit |
| `partial-hit-empty` | `hit(T())` in the same place | `acme`, empty |
| `partial-hit-both` | the same | `legacy` and `acme`, both empty |
| `partial-hit-candidate` | the same | `acme` with a `hit` that does not fit |

All seven are right moves: clang++ 19 and g++ 14, at C++20 and at C++23, build
both images without a warning, and every program returns 7.

## Command

    sh run.sh <slip> <directory> <c++20 or c++23>

It verifies `after/` against `before/` by hand, and then runs `migrate run` on
`before/` (a harness command, so the script sets `SLIP_HARNESS=1`), once in its ordinary mode and once with
`--site-ladders --judge-rounds 10`.

## Expected

`partial-*-empty` and `partial-*-both`: `verdict verified`, and both runs publish.
Without the header's `namespace acme { }` that is what main does. `concept` is
to reach the same once a check that failed is accepted from its record.
`partial-*-candidate`: open, see the last section.

## Observed on main

The same at C++20 and at C++23:

| Directory | `verify` | Ordinary | Site ladders |
|---|---|---|---|
| `concept` | not verified: `derived_indeterminate`, `substitution/row-unresolved` | published | nothing published |
| the six `partial-*` | not verified: `derived_changed`, field `attempt` | published | nothing published |

For `concept` the unresolved row is refused first, whatever its key. The
different key stands behind it: with the row accepted in a trial build, the
program was still refused, and with the namespace written from the class's point
of view as well, it was verified with no finding.

## Where it comes from

In Slip's reading of the record, not in the record. The front end names the
namespace and the class that brings it (`partial-hit-empty`, before and after):

    'hit' -> (unresolved) key=partial:X<legacy::E, void> how=adl adl-ns=legacy adl-cls=legacy::E adl-bring=legacy<-legacy::E routes=none failed
    'hit' -> (unresolved) key=partial:X<acme::E, void>   how=adl adl-ns=acme   adl-cls=acme::E   adl-bring=acme<-acme::E   routes=none failed

`lookup` in `crates/slip_digest/src/subst/attempt.rs` writes each associated
namespace through `scope`, that is through `write_ref`: the namespace's own
point of view. The own point of view of a namespace that a read-only file opens
is not mapped, so the row says `acme` after the move and `legacy` before it.
spec/verify.md §2.1, rule 2, maps the namespaces around an owned member from the
member's point of view, whoever else opens them; `E` is owned, so the
namespace it brings is `legacy` in both images. No record is missing.

In a trial build that wrote the namespace from the point of view of each class
that brings it, the four `-empty` and `-both` programs were verified with no
finding and published by the site ladders. The two `-candidate` programs stayed
refused.

## What the two `-candidate` programs differ in

Something real. After the move the lookup searches the dependency's `acme`,
finds its function and rejects it; before the move it finds nothing:

    partial-eq-candidate   before  routes=none                             fail=sema_invalid_operands
                           after   routes=adl-ns(acme->acme::operator==)   fail=sema_invalid_operands
    partial-hit-candidate  before  routes=none                             fail=sema_undeclared_var_use
                           after   routes=adl-ns(acme->acme::hit)          fail=sema_ovl_no_viable_function_in_call

`partial-eq-candidate` differs in the route alone, `partial-hit-candidate` in the
route and in the reason of the failure, which the `attempt` field also holds. In
both, the specialization is rejected before and after, so the value stays. A
different point of view cannot make these rows equal; whether a new candidate
that a failed lookup rejects may be accepted is a question of its own.
