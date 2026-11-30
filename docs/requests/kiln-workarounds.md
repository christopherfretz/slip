# Kiln workarounds in Slip (ledger)

Kiln's implementation is frozen until Thursday 2026-12-03. On 2026-11-30 at 08:31 ET the operator ruled:
- A tiny workaround for a Kiln defect may go into Slip, but only if it is recorded here.
- Anything that would mean redesigning an implementation is not worked around. Report it to kiln-helper as critical, with a minimal reproduction.

When Kiln resumes, hand this ledger to kiln-helper. Remove each workaround once the fix is at Slip's pin, and delete its row.

| # | Kiln defect (Kiln WP, if any) | Reproduction | Slip location | How to remove | Added (WP, date) |
|---|---|---|---|---|---|
| 1 | `Ast::first` does not chain namespace-alias re-declarations: an alias's `prev` "is not yet a redeclaration-chain link" (`kiln/spec/ast.md` §4.2), so `first(d) == d` for each `namespace GL = X;`, and a use's qualifier names only the declaration lookup chose (in the reproduction, the latest). Not a redesign: alias re-declarations need the same `prev`/`first` link other re-declarable declarations have. | `namespace X { struct P { int v = 1; }; } namespace GL = X; /*D1*/ namespace GL = X; /*D2*/ int u() { return GL::P{}.v; }`: `first(D1) == D1`, `first(D2) == D2`; the use's qualifier entry's entity is D2. Wanted: `first(D2) == D1` (and so `first(D1) == D1`), for re-declarations in one file or in two, at namespace and block scope. | `crates/slip_refactor/src/relocate/mod.rs` `AliasRedecls` and `alias_scope` (groups aliases by declaring scope, name and target; block scope by function, over-grouping sibling blocks); used by `survey_directives.rs` (kind 24 reach, `canon`) and `keyless.rs` `alias_ties` (`all`). | When Kiln links alias re-declarations: delete `AliasRedecls`/`alias_scope`; `canon(d)` becomes `ast.first(d)`, and `all(d)` the re-declaration chain of `first(d)`. Keep the tests `survey_kind_24_redeclared_aliases_share_reach` and `fold_wk2_ties_every_alias_redeclaration`; block-scope over-grouping goes away (update that test's sibling-block expectation to `[]` for the unused block). | WP-192 FR2, 2026-11-30 |
