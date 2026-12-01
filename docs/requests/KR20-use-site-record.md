# KR20 — the odr-use bit as a contract (a use-site record only if wanted)

A request from Slip to Kiln. Status: **for Thursday 2026-12-03**, not sent. Read at Kiln `fd3b10ed0` (Slip's pin) and Kiln main `76435783a`. On both, `DeclFlags::USED` (`kiln_ast/src/decl.rs:354`) is set on a declaration's first declaration by `Sema::mark_used` (`kiln_sema/src/expr.rs:1342`), and `Sema::mark_used_at(d, loc)` (`expr.rs:1356`) has the use's location in hand. That location reaches only `note_undefined_use` (`kiln_sema/src/undefined_used.rs:48`), which keeps the first use of each undefined entity for a diagnostic. Nothing on the `Ast` says where a declaration is used.

## The Slip need

The namespace move leaves a class under the old root when one of its members is declared in an owned file, defined in a binary that is not rebuilt, and odr-used by owned code (S2, `09` §4). Implicit uses count:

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

**What S2 needs is per translation unit, not per file** (review of WP-217, N-2). The fold reads the `used` facts only as a union over every blob of every observer (`slip_reduce/src/fold.rs`, `all_used_declared_only`; `spec/migrate.md` §4.3), so the file a use is recorded in never changes the stay set. Since WP-217 fix round 1, a member Kiln marks used and the scan cannot place is recorded in the main file's blob, with the same stay decision. Kiln's per-TU `DeclFlags::USED` bit, which exists, is therefore enough for S2.

## What Slip does today

`relocate/defined.rs` scans every expression for the kinds that name a declaration (`DeclRefExpr`, `MemberExpr`, `CXXConstructExpr`, `CXXBindTemporaryExpr`, `new` and `delete`, `throw`, unresolved lookups) and emulates implicit destructor calls (variables, by-value parameters of defined functions, fields and bases of classes whose destructor is defined in the translation unit, in the class or out of line). That is a second, partial copy of Kiln's `mark_used` call sites (ledger row 13).

The scan is cross-checked against `USED` (WP-217 and its fix round 1):
- Kiln marks a watched member used and the scan found no use: the member is recorded as used in the main file and counted (`used_attributed`). `new legacy::M[2]` above is such a case.
- The scan found a use and Kiln does not mark it: counted (`used_unconfirmed`), not refused. These are the scan's over-reads: a use in a template never instantiated, a dependent member name matched by spelling, an unevaluated operand (`sizeof(legacy::M::s)`, `decltype`, `noexcept`, `static_assert`), a constant-expression read of a static data member, an overload that was not selected, and the destructor of a by-value parameter in a defined function (Kiln does not mark it, since in the Itanium ABI the caller destroys the parameter). On LLVM `lib/Support` (142 translation units) the count is 3,585, over 119 of them. Each can keep a class under the old root needlessly.

## What is asked

The minimum, for S2:

1. **`DeclFlags::USED` as a stated contract**, so Slip can delete the scan and read the bit alone. Kiln's spec says which uses set it: every odr-use ([basic.def.odr]) in code that is not a template pattern and not an unevaluated operand, implicit ones included (subobject and array-element destructors, `new[]`'s destructor, inherited and defaulted special members, coroutine and range-`for` calls); on the first declaration of the entity; and in which cases it is deliberately not set (a by-value parameter's destructor in the callee). A conformance test in Kiln pins each case against clang's `used` (the review of WP-217 found the two agree on about 85 shapes).
   The contract also states these four points, each found by re-check b of WP-217 fix round 1 (its SF-3):
   - **Discarded statements.** A use in a discarded statement (the branch `if constexpr` does not take), in an unevaluated operand (`decltype`, `noexcept`, `sizeof`, a `requires` expression) or in a template that is never instantiated does not set the bit ([stmt.if]/2, [basic.def.odr]/3, [temp.inst]). Kiln leaves each unmarked today, correctly; the contract makes it a guarantee, so a scan that marks them (Slip's does) is known to over-read.
   - **The `operator delete` of a virtual destructor.** The definition of a virtual destructor, implicit or written, odr-uses the class's non-array deallocation function, found as if for `delete this` ([class.dtor]/16, [basic.def.odr]/8). `struct M { virtual ~M() {} static void operator delete(void *); };` with `M` defined or derived from in the translation unit marks `M::operator delete` used though no `delete` is written. Slip's scan does not see this use; the cross-check attributes it (`fold_wp217_fr2_deleting_dtor_shapes`).
   - **An over-mark shared with clang.** A member's destructor is marked used when the holder's destructor is only declared here and defined in another translation unit (`struct H { legacy::M m; ~H(); };` and `H h;`): clang's `-ast-dump` marks `~M()` `used` there too, although this translation unit emits no call to it. The contract names it as a case where the bit is set without a use in this translation unit's object, so that Kiln keeps agreeing with clang rather than "fixing" one side.
   - **The ABI of a by-value parameter's destructor.** Under the Itanium C++ ABI the caller destroys a by-value argument, so the callee's definition does not mark the parameter type's destructor and each call site does ([expr.call]/7 leaves it implementation-defined). Under the Microsoft ABI the callee destroys it. The contract states which ABI the bit follows (the target's), and Slip's reading assumes Itanium today.
2. **Optional: virtual members used through a vtable.** Kiln does not mark a virtual member `USED` when the vtable that names it is used (review X5). S2 does not need it today, since a declared-only virtual member holds its class whether or not it is used. With it, S2 could keep a class only when its vtable is emitted.

**A per-file record is not needed for S2**, and this request drops it. A use-site record (one row `(first declaration of d, loc)` per `mark_used_at(d, loc)`, or per `(d, file)`) would add only where a use is: a plan could then say which file needs a prebuilt definition ("`legacy::M` stays: `~M()` used at u.cpp:3"). Its consumers would be the plan's explanation of an S2 stay and the census, not the stay decision. Ask for it only if those reports are wanted; the two design questions it raised (a default argument's uses, and uses during instantiation, both placed at the call or the point of instantiation) go with it.

## Reproduction

The three uses in the example above: Kiln marks `M::f` and `M::~M` `USED`, and Slip's scan places `M::f` and the `~O()` use, but not `new M[2]`'s. Slip's pinning tests are `fold_wp217_used_unplaced_attributed`, `fold_wp217_fr1_implicit_use_variants`, `fold_wp217_used_unconfirmed_counted` and the two `fold_wp217_n1_followup_*` over-reads (`crates/slip_refactor/tests/relocate_fold.rs`).

## Size and the migration

**S** for item 1: documentation and conformance tests over an existing bit, plus any case the tests show missing. Item 2 is S to M. Neither blocks the move on LLVM, where every file is rebuilt. Both are on the operator's migration path, where prebuilt dependencies define members that owned code uses: today the scan's over-reads keep classes under the old root needlessly.

## What it removes

`slip_refactor/src/relocate/defined.rs`: the expression scan, the implicit-destructor emulation (`held_record`, `pointee_record`, `class_destroys_subobjects`) and the `USED` cross-check (`cross_check_uses`). S2 then reads `USED` alone and records each used member in the main file. Ledger row 13.
