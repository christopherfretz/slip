# Kiln workarounds in Slip (ledger)

Kiln's implementation is frozen until Thursday 2026-12-03. On 2026-11-30 at 08:31 ET the operator ruled:
- A tiny workaround for a Kiln defect may go into Slip, but only if it is recorded here.
- Anything that would mean redesigning an implementation is not worked around. Report it to kiln-helper as critical, with a minimal reproduction.

When Kiln resumes, hand this ledger to kiln-helper. Remove each workaround once the fix is at Slip's pin, and delete its row.

| # | Kiln defect (Kiln WP, if any) | Reproduction | Slip location | How to remove | Added (WP, date) |
|---|---|---|---|---|---|
| 1 | Kiln does not link a `UsingDirective` decl to its written-ref row: the target row of `using namespace N;` has no `enclosing` (or other field) naming the directive, and the decl has no row id. | `namespace legacy { namespace sub { int y; } int f() { using namespace sub; return y; } }`: the `sub` row (role `UsingDirective`) cannot be mapped to the `UsingDirective` decl except by position. | `crates/slip_refactor/src/requalify/context.rs` `UnitContext::directive_of_row` (index `udir_decl_by_hi`), used by `rules.rs` `holder_decl`: joins the row's `range.hi` with the decl's `decl_extents` name `hi` (an identity join by position, a second reader of the link). | Kiln records the directive on its target row (e.g. `enclosing = the UsingDirective decl`, as aliases already do), or gives `WrittenRefs::directive_row(decl)`; then `holder_decl` reads it and `directive_of_row`/`udir_decl_by_hi` are deleted. | WP-195 FR2, 2026-11-30 |
| 2 | Kiln gives a `FoundScope` per written row but not per member of a definition-context found set (`found_at_definition`), so whether a found member was found in a local scope (block, parameters, class, template parameters) is not recorded. | `template <class T> int f(T t) { int k = 0; return g(t, k); }`: the dependent call's found set members have no scope kind; Slip must tell a local `k`-like member from a namespace-scope one. | `crates/slip_refactor/src/requalify/rules.rs` `is_local_decl` (walks decl kinds and contexts: re-derives the scope kind lookup already knew; N-B4). | Kiln adds the scope kind to each `FoundDecl` of `found_at_definition` (the `FoundScope` it computes for resolved rows); `verdict_dependent` reads it and `is_local_decl` is deleted. | WP-195 FR2, 2026-11-30 |
