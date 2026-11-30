# Kiln workarounds in Slip (ledger)

Kiln's implementation is frozen until Thursday 2026-12-03. On 2026-11-30 at 08:31 ET the operator ruled:
- A tiny workaround for a Kiln defect may go into Slip, but only if it is recorded here.
- Anything that would mean redesigning an implementation is not worked around. Report it to kiln-helper as critical, with a minimal reproduction.

When Kiln resumes, hand this ledger to kiln-helper. Remove each workaround once the fix is at Slip's pin, and delete its row.

| # | Kiln defect (Kiln WP, if any) | Reproduction | Slip location | How to remove | Added (WP, date) |
|---|---|---|---|---|---|
| 1 | A namespace declaration records no written-inline bit of its own and no `Loc` of its `inline` keyword. `NamespaceData::is_inline` is the entity's: an extension takes the original's (`kiln_sema` `check_namespace_inline_mismatch`), so Slip cannot ask whether one opening is written `inline`. Audit 2026-11-30 §6 row 7. | `inline namespace v1 { int a; }` then `namespace v1 { int b; }`: both declarations report `is_inline() == true`, but only the first is written `inline`. Wanted: the second reports written-inline `false` (and the first `true`, with the keyword's `Loc`), including the nested form `namespace a::inline v1 {` (written-inline `true` on `v1` only) and an `inline` from a macro (`#define INL inline` / `INL namespace v1 {`: `true`). | `crates/slip_refactor/src/relocate/blocks.rs` `opening_inline` (with `opening_run`, `run_tokens`, `opening_form`, `lexical_enclosing_names`): a whitelist over the bytes from the opening's first token to its name; anything outside it answers `Unclear` and the opening refuses `inline_mismatch` (over-refusals listed in `docs/wp/WP-193.md` "Fix round 7"). | When the bit lands at Slip's pin, `opening_inline` reads it and the whitelist (`opening_run`, `run_tokens`, `opening_form`, `lexical_enclosing_names`, `WrittenInline::Unclear`, `root_inline_unclear`) is deleted; the over-refusal tests in `relocate_refusals` (`fr7_over_refusals_…`, `fr7_a_macro_named_like_a_keyword_…`) then assert that the rename stands. | WP-193 fix round 7, 2026-11-30 |
