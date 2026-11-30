# KR20 — where each odr-use is, not only whether

A request from Slip to Kiln. Status: **for Thursday 2026-12-03**, not sent. Read at Kiln `fd3b10ed0` (Slip's pin) and Kiln main `76435783a`. On both, `DeclFlags::USED` (`kiln_ast/src/decl.rs:354`) is set on a declaration's first declaration by `Sema::mark_used` (`kiln_sema/src/expr.rs:1342`), and `Sema::mark_used_at(d, loc)` (`expr.rs:1356`) has the use's location in hand. That location reaches only `note_undefined_use` (`kiln_sema/src/undefined_used.rs:48`), which keeps the first use of each undefined entity for a diagnostic. Nothing on the `Ast` says where a declaration is used.

## The Slip need

The namespace move leaves a class under the old root when one of its members is declared in an owned file, defined in a binary that is not rebuilt, and odr-used by owned code (S2, `09` §4). Slip must know, per file, which declared-only members that file's code odr-uses, implicit uses included:

```cpp
// h.h (owned)
namespace legacy { struct M { M(); ~M(); void f(); }; }   // defined in a prebuilt library

// u.cpp (owned)
#include "h.h"
void g(legacy::M &m) { m.f(); }            // explicit: a written reference
void h() { legacy::M *p = new legacy::M[2]; (void)p; }
                                           // implicit: ~M() is odr-used ([expr.new]/28)
struct O { legacy::M m; ~O() {} };         // implicit: ~O() destroys m, so uses ~M()
```

Moving `M` to `acme` while `~M()` stays defined as `legacy::M::~M()` in the prebuilt library makes a link failure that verify cannot see, since verify rebuilds only owned code.

## What Slip does today

`relocate/defined.rs` scans every expression for the kinds that name a declaration (`DeclRefExpr`, `MemberExpr`, `CXXConstructExpr`, `CXXBindTemporaryExpr`, `new` and `delete`, `throw`, unresolved lookups) and emulates implicit destructor calls (variables, by-value parameters of defined functions, fields and bases of classes whose destructor is defined). That is a second, partial copy of Kiln's `mark_used` call sites (ledger row 13).

Since WP-217 the scan is cross-checked against `USED`:
- Kiln marks a watched member used and the scan found no use: the extract fails closed (`use_unplaced`), naming the member. `new legacy::M[2]` above is such a case.
- The scan found a use and Kiln does not mark it: counted (`used_unconfirmed`), not refused. These are the scan's over-reads. WP-217's probes found four kinds: a non-dependent use in a template that is never instantiated, a dependent member name matched by spelling, an unevaluated operand (`sizeof(legacy::M::s)`, `decltype`, `noexcept`, `static_assert`), and the destructor of a by-value parameter in a defined function. Kiln does not mark that destructor, since in the Itanium ABI the caller destroys the parameter. On LLVM `lib/Support` (142 translation units) the count is 3,585, spread over 119 of them.

The cross-check works per translation unit, not per file. A use the scan places in the wrong file passes.

## What is asked

1. **A use-site record.** For each `mark_used_at(d, loc)` outside a template and outside an unevaluated operand, one row `(first declaration of d, loc)`. `loc` is the expression or declaration whose evaluation needs `d`: the `new` for `new M[2]`'s destructor, the destructor's body for a subobject's destructor, the variable for a local's destructor. Kept only when written references are recorded (`ParseOptions::written`), as written-reference rows are.
2. **Cost target.** Deduplicated by `(d, FileId of loc)`, it is one row per entity per file. That is enough for S2, and much smaller than one row per use. Kiln chooses the granularity: per use, or per (entity, file).
3. **Design question.** A default argument's uses are noted where a call uses the argument (`queue_default_arg_uses`). Should the record follow the same rule? Slip would take the call's location, since the call's file is the one that needs the definition.
4. **Design question.** Uses made while instantiating a template (`note_used_for_instantiation`) fall at the point of instantiation. Is that `loc` the one recorded, and in which file? For S2, the file whose code caused the instantiation is the one that needs the definition.

## Reproduction

The three uses in the example above. With the record, Slip expects rows `(M::f, u.cpp)`, `(M::~M, u.cpp)` from the `new` and `(M::~M, u.cpp)` from `~O()`. Today only `USED` on `M::f` and `M::~M` can be read. Slip's pinning tests are `fold_wp217_used_unplaced_refuses` and `fold_wp217_used_unconfirmed_counted` (`crates/slip_refactor/tests/relocate_fold.rs`).

## Size and the migration

**M.** It is a recording hook at `mark_used_at` and a table, with no new analysis. It does not block the move on LLVM, where every file is rebuilt. It is on the operator's migration path: there, prebuilt dependencies define members that owned code uses, and the scan's misses now refuse.

## What it removes

`slip_refactor/src/relocate/defined.rs`: the expression scan, the implicit-destructor emulation (`held_record`, `pointee_record`, `class_destroys_subobjects`) and the `USED` cross-check (`cross_check_uses`). Ledger row 13.
