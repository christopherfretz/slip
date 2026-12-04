# KR16 — operator written-reference rows that name their expression, and Kiln's own ADL set for them

A request from Slip to Kiln. Status: the ADL defect part was **sent** to kiln-helper on 2026-11-30 at 13:1x ET, early, with the operator's go. Kiln WP: pending. kiln-helper had already answered at 12:58 that these fixes are on Kiln main (see below). The `ExprId` and extent part is **for Thursday 2026-12-03**, not sent. Read at Kiln `fd3b10ed0` (Slip's pin), `fba458ceb` (PR #61) and main `76435783a`.

Naming: K1, K2, K3 and K5 here are WP-191's names for Kiln defects. This K1 is not design 10's lex record ([KL1](KL1-lex-record.md)).

## The Slip need

The migration requalifies names whose meaning comes from argument-dependent lookup, operators included. Slip must read, for each written operator, the associated namespaces and classes Kiln used, and join the row to the expression it belongs to. At `fd3b10ed0` Slip does neither from Kiln's record:
- Several operator rows carry a wrong ADL set or none (the defects below).
- `WrittenRef` has no `ExprId`: its fields are range, entity, found, enclosing, qualifier, role, flags and how. Slip joins operator rows to expressions by location.

So `slip_kiln` holds a second ADL computation (`written_assoc.rs`, 863 lines) and a walk that mirrors Kiln's recorder.

## The ADL defects (the part sent early)

| WP-191 name | Defect | Reproduction | Kiln WP (on Kiln main, not at `fba458ceb`) |
|---|---|---|---|
| K1 | The spec-table (`SpecRef`) operator ADL set is computed on the converted operands, not the written ones. | `struct B {}; bool operator==(B, B);` then `namespace n1 { struct D1 : B {}; }` then `template <class T> bool pe(T x) { return x == x; }` then `bool r = pe(n1::D1{});`. Kiln at `fd3b10ed0` gives namespaces `{::}` and classes `{B}`; clang associates `n1` and `n1::D1` as well, so the set is `{n1, ::}` and `{D1, B}`. | WP-3789 (#1000) |
| K2 | A `co_await` row carries no ADL set, and a plain `co_await` is not marked builtin. | A `co_await e` whose `await_transform` result has an `operator co_await` found by ADL. | WP-3790 (#1001). The definition-context gate of WP-3717 for `co_await` is WP-3842 (open; ledger rows 1-2). |
| K3 | A member operator row carries no non-member ADL set. | `namespace n { struct A { bool operator<(const A&) const; }; bool operator<(A, int); }` then `n::A a; bool y = a < 1;`. The row for `<` must carry `n`. | WP-3791 (#1003) |
| K5 | No spec rows for an `explicit(bool)` expression; synthesized guides and explicit specializations. | `template <class T> struct H { template <class U> explicit(sizeof(U) > 8) H(U); };` then `H v = 1;` | WP-3794 (#1006). K-f1 (CWG727) is WP-3812, open. |

Slip asks Kiln to confirm the table against its WPs and to say whether any part was left out. Once the pin is at or past these WPs, Slip re-runs these reproductions. Anything still wrong comes back as a new row against its WP.

**Re-run at the pin `76435783a` (WP-218): all four fixed**, and K-f1 with K5 (WP-3794's CWG727 part) outside class templates; in a class template K-f1 is still wrong (WP-218 review WA-1, ledger row 79, batch item 28). One gap came back: ledger row 78, a condition made non-dependent while Kiln synthesizes an alias template's guide has no row (batch item 27).

**Re-run at the pin `d3d1d6964` (WP-270 / WP-279 FU-2):** Kiln WP-4189 closed ledger row 78's missing-row gap by recording the resolved lookup for an alias-template deduction-guide `explicit(expr)` condition made non-dependent on the written alias template (Kiln `spec/ast.md` §18.9.2). Slip's operator walk does not reach alias-template-keyed spec rows, so `wp218_k5_alias_guide_condition_made_non_dependent_fails_closed` (formerly `wp218_k5_alias_guide_condition_made_non_dependent_has_no_row`) now fails closed with `Unknown(operator/unwalked-spec-row)`. Rather than extending Slip's walk to cover alias-template-keyed rows, KR16's operator rows must carry them (item 4 below) so the walk is deleted instead.

## What is asked (the part for Thursday)

1. **Per operator written-reference row, the `ExprId` of the expression it was recorded for**, and the expression kind (binary, unary, call, subscript, member access, rewritten comparison, `co_await`). Recorded where the row is made; 4 bytes per row, or a parallel cold column.
2. **The row's written extent**: the operator token, or for a call or subscript the span from the callee to the closing bracket. This may share KR17's punctuation `Loc`s.
3. **Question: rewritten and synthesized forms.** For `a != b` rewritten to `!(a == b)` and for a surrogate call, should the row name the written expression, the rewritten one, or both? Slip needs at least the written one.
4. **Alias-template-keyed `explicit(expr)` rows (Kiln WP-4189, `spec/ast.md` §18.9.2).** Where a deduction-guide `explicit(expr)` condition becomes non-dependent during alias-template guide synthesis and Kiln records the resolved operator lookup on the written alias template (e.g. `GA2`, `wp218_k5_alias_guide_condition_made_non_dependent_fails_closed`), that row must carry the same `ExprId`, expression kind and written extent as items 1–2 and be surfaced as an operator row directly, so `written_ops`'s walk is deleted rather than extended to alias-template spec keys.

## Slip code it deletes

`slip_kiln/src/written_assoc.rs` (the whole file; `compute_type_assoc` 549). In `slip_kiln/src/written_ops.rs`: `is_member_only_operator` 547, `row_spec_for` 2992, `find_main_kiln_row` 3180, `find_kiln_row` 3227, `unpeel_implicit` 3482, `surrogate_call` 3577, `rewritten_calls` 3636 and `is_overloadable_expr` 3673. In `slip_kiln/src/written.rs`: `found_scope_of` 589, `scope_of_decl` 606, `scope_of_ctx` 686 and `adl_scope_of_decl` 728. These are ledger row 30 and audit §6 row 30.

With the defect fixes at the pin, Slip also stops reading ADL by class-path prefix and reads `AdlSet::namespaces()` (ledger row 9 until WP-218 fix round 3 deleted it; the attribution Slip still does is row 42). That part is Slip's work.

## Size and the migration

The defect fixes are done on Kiln main, so they cost one pin move. Items 1 and 2 are **M**: recorded where the row is made, with no new analysis. Item 3 is a design question. The defect fixes block a trusted run of the operator's migration: ledger row 9 (deleted at the pin `76435783a`) failed open for `how = Both`, and Slip reading `namespaces()` depends on Kiln's set being right. Items 1 and 2 do not block it: `operator_exprs` has no consumer outside `slip_kiln` today, and the code above is deleted rather than relied on.

## Design or implementation

| Part | Kind |
|---|---|
| Defect fixes K1, K2, K3, K5 | **Implementation**; done on Kiln main per kiln-helper. |
| 1 `ExprId` and kind per row | **Implementation.** |
| 2 Extent | **Implementation** if KR17's `Loc`s are recorded; otherwise a small **design** choice. |
| 3 Rewritten forms | **Design question.** |
| 4 Alias-template-keyed `explicit(expr)` rows (WP-4189) | **Implementation** (same fields as items 1–2 on alias-template-keyed rows). |

## What Slip does until then

`written_ops` keeps its walk and its own ADL set, and fails closed where it cannot join a row. Ledger row 30 (row 9 was deleted by WP-218 fix round 3).
