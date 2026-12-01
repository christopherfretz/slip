# KQ2 — the declarations a designator names (designated members)

A request from Slip to Kiln. Status: **sent** by Slip's coordinator (Kiln WP-3872), 2026-12-01; not blocking. From WP-220 fix round 2 (design 220r §5). Ledger rows [100 and 101](kiln-workarounds.md).

## What is asked

Given a parsed translation unit and a designator text, Kiln parses the text as a qualified declarator-id with an optional parameter-declaration-clause, at the end of the unit, in the global namespace, and returns the declarations it designates:

- the lookup Kiln already runs for an out-of-line redeclaration such as `T legacy::f(const legacy::Mine &)` (\[dcl.meaning\]/1: a member of the named namespace or of its inline namespace set);
- every declaration of the name when no clause is given;
- the redeclaration's signature match when a clause is given.

One option adds the members that lookup cannot see (hidden friends, entities first declared at block scope), flagged as such. Errors are returned, not diagnosed into the unit.

The designator is read in the unit as it is. This is not WP-3848 (counterfactual lookup). KR19 item 8 and WP-3696's first version (`N::f`) cover the half with no clause.

## Why

A migration policy names entities as the user writes them: `stay legacy::f(const legacy::Mine &)`, `stay legacy::In` for `legacy::lts_1::In`, `stay legacy::ff` for a function template, `stay legacy::aa` for a block-scope `extern`. With no query, Slip matches the text against display names (`resolve_policy` in `slip_reduce`, `kept_names` in the verify harness). That is a second implementation of C++ name lookup in Slip, which the operator's rule forbids (Kiln is mutable: fix at the source).

## Reproductions

```cpp
namespace legacy {
inline namespace lts_1 { struct In {}; }
template <class T> int ff(T);
struct Mine {};
int f(const Mine &);
int f(int);
void g() { extern int aa; }
template <class T> struct TR { friend int tget(const TR &) { return 1; } };
}
```

| Designator | Wanted |
|---|---|
| `legacy::In` | `legacy::lts_1::In` |
| `legacy::ff` | the function template `legacy::ff` |
| `legacy::f(const legacy::Mine &)` | the first `f` only |
| `legacy::f` | both `f` |
| `legacy::aa` | none by lookup; with the option, the block-scope `aa`, flagged |
| `legacy::tget` | none by lookup; with the option, the hidden friend, flagged |
| `legacy::nothing` | none, with no diagnostic in the unit |

## What Slip does with it

One function in `slip_kiln`, mapped from `DeclId` to `KeyId` by the walk. Both `slip_reduce::fold::resolve_policy` and the verify harness's `kept` writer use it, so the planner and the check bind a target the same way and neither matches strings. Then ledger rows 100 and 101 are deleted, and the `stay_target_unnamed` pins of `crates/slip_refactor/tests/relocate_render.p1` whose target it designates come off.

## Size and migration

Size S to M: the lookup exists for redeclarations, and this request asks for an entry point to it. Migration: yes. Every `stay` line of the operator's policy is bound through it. Until it lands, a target no display name matches is refused (`unbound no_unit`), not dropped.
