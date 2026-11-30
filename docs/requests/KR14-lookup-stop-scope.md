# KR14 — where unqualified lookup stopped, on each definition-context found set

A request from Slip to Kiln. Status: **for Thursday 2026-12-03**, not sent. Read at Kiln `fd3b10ed0` (Slip's pin) and at Kiln main `76435783a`. On both, `FoundSet` holds `decls: &[FoundDecl]` (the declaration and its found shadow), `how` and `flags` (`FOUND_ADL`, `FOUND_DEPENDENT_BASE`, `FOUND_UNRESOLVED_USING`). It records neither the scope where lookup stopped nor how a declaration was made visible.

## The Slip need

The migration moves the declarations of an old root namespace into a new one. Inside a template, a dependent call's definition-context lookup is part of its meaning. Slip must prove that, after the move, ordinary unqualified lookup at the pattern finds the same set, stops at the same scope, and is hidden by the same declarations:

```cpp
namespace legacy {
  void f(int);
  namespace detail {
    void f(long);                       // hides legacy::f for the call below
    template <class T> void g(T t) { f(t); }
  }
}
// Move only legacy::detail::f into ::acme::detail. Lookup at the pattern
// no longer stops in legacy::detail; it finds legacy::f(int). The set
// Kiln records changes, but Slip cannot tell "stopped at another scope"
// from "the same scope gained a member" without walking scopes itself.

namespace dep { void h(int); }
namespace legacy {
  using dep::h;                          // visible through a using-declaration
  template <class T> void k(T t) { h(t); }
}
// Whether h is found because of the using-declaration, a using-directive
// or a declaration in that scope decides whether moving the
// using-declaration changes the lookup.
```

Today Slip rebuilds this. It walks the lexical chain from the site's `enclosing`, closes it at a using-directive or a using-declaration of the name declared before the site, and looks for a hider in each namespace a rule matches.

## What is asked

For each definition-context found set of an unqualified name (§18.12 sets, and the `OperLookups` sets of a pattern's operators):

1. **The stop scope:** the scope in which ordinary unqualified lookup found its first declaration, or "none" when lookup reached the global scope empty. One `DeclId` (or the TU), recorded where lookup returns.
2. **Per found declaration, how it was made visible:** declared in the stop scope; through a using-declaration (the shadow already says so); through a using-directive (which directive); or through an inline namespace.
3. **Cost target:** a few bytes per set, only when written references are recorded, and no new lookup.

## Slip code it deletes

`slip_digest/src/gpat.rs` (ledger row 22): `chain_at` 1019-1116, `hider_refs` 1130, `index_using_decl` 1242, `is_implicit_unnamed_ns_using` 1276, `declared_before_site` 1400.

## Size and the migration

**M**: kept at the point where lookup returns, with no new analysis. It does not block the namespace move on LLVM. It is on the path of the operator's migration: today any site whose chain cannot be named is `Chain::Closed`, which refuses.

## Design or implementation

| Part | Kind |
|---|---|
| 1 The stop scope | **Implementation**, plus one **design question**: for a class scope with dependent bases (`FOUND_DEPENDENT_BASE`), is the stop scope the class, or "unknown until instantiation"? |
| 2 How each declaration was made visible | **Design question**: is the using-directive (when there is one) already available where lookup returns, or does recording it cost a second pass? If it costs more than the stop scope, Slip takes 1 alone first. |
| Question: should the same record cover the lookup that ran at a written reference that resolved (not only definition-context sets)? Kiln WP-3696 (unqualified lookup at a written position, design on Kiln branch `ext/design-3696`) touches the same tables. | **Design question.** |

## What Slip does until then

The emulation above, failing closed: an unnamed scope, a chain longer than the limit, or a name with no location gives `Chain::Closed`, and the site is strict. Ledger row 22.
