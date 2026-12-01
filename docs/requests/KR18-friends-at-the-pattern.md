# KR18 — friends in class template patterns: what they redeclare, where they come from, and their head names

A request from Slip to Kiln. Status: **for Thursday 2026-12-03**, not sent. Read at Kiln `fd3b10ed0` (Slip's pin), `fba458ceb` (PR #61) and main `76435783a`. Several parts are already done on Kiln main; they are listed so that kiln-helper can confirm them, not redo them.

## Already done on Kiln main (not at `fba458ceb`; at Slip's pin `76435783a` since WP-218)

| Slip name | What | Kiln WP |
|---|---|---|
| K-b | A qualified friend `N::peek`, where both `N` and an inline namespace of `N` declare a match, binds the first declared, as clang does. | WP-3799, WP-3806 |
| K-l | Sibling inline-namespace candidates for a friend are diagnosed as ambiguous. | WP-3825 (`351da4cbb`) |
| friend head | `Ast::friend_head_refs(fd)` and `decl_written_exprs` give a friend's head names; `spec/ast.md` §23.4.1 covers function templates. | WP-3782 (`b8ad5d0bd`) |

Reproduction for K-b: `namespace N { inline namespace I { void peek(); } void peek(); }` then `class C { friend void N::peek(); };`. clang befriends `N::I::peek`.

Slip removed ledger rows 7 and 33 with the pin move to `76435783a` (WP-218). Item 4 below asks only for confirmation.

## The Slip need

The migration moves functions that class templates befriend. To keep the friendship, Slip must know which declaration a friend in a pattern redeclares, before any instantiation. It must also know, for a friend Kiln made by instantiating a class, which pattern friend and which class specialization it came from:

```cpp
namespace legacy {
  void f(int);
  template <class T> void h(T);
  template <class U> struct S {
    friend void legacy::f(int);                    // (1) redeclares legacy::f, at the pattern
    template <class T> friend void legacy::h(T);   // (1) redeclares the template legacy::h
    friend void g(S);                              // (2) [namespace.memdef]/3: declares legacy::g
    friend void k(U);                              // depends on U: per specialization
  };
}
legacy::S<int> s;                                  // (3) which friends this instantiation made
```

At the pin a qualified friend in a pattern that is matched per specialization is recorded with `FriendFormFlags::DEPENDENT` and one candidate entity. Kiln main still does this (`kiln_sema/src/class/friend.rs` near 625 and 798). `Ast::instantiated_from` does not cover friends.

## What is asked

1. **The qualified friend resolved at the pattern.** For a friend in a class template pattern whose qualifier and declarator do not depend on the template's parameters, the declarations it redeclares, recorded at the pattern (a found set, as for a dependent call's definition context). For one that does depend on them, `DEPENDENT` as today, with the complete candidate set rather than one candidate.
2. **The unqualified friend's target namespace and redeclared declaration** ([namespace.memdef]/3): the innermost enclosing namespace, and the prior declaration it redeclares there, or none. Since Kiln WP-3781 (at Slip's pin `76435783a`) an unqualified friend class template in a pattern is left unlinked, as clang does, and nothing records what it redeclares: Slip keys it in its class and fails closed (ledger row 47, 34 pairs). `namespace N { template <class> struct X; template <class T> struct S { template <class> friend struct X; }; }` against `friend struct N::X`: both befriend `N::X`, and Slip cannot see it at the pattern.
3. **`instantiated_from` for friends:** for each friend declaration Kiln makes by instantiating a class, the pattern friend it came from and the class specialization that made it. Kiln keeps a sparse map for fields, enumerators, parameters, typedefs and locals; this asks for friends in it, or in a map like it.
4. **Confirm** that WP-3782's head names cover a friend function template's head and a friend class template's head, and that they are total (every written name in the head has a row).

Cost target: one cold row per pattern friend and per instantiated friend, recorded where Kiln matches the friend today.

## Slip code it deletes

| Ledger row | Slip location (on `main`) | With |
|---|---|---|
| 10 | `slip_refactor/src/relocate/mod.rs`: `functions_by_name` 629-645 | item 1 |
| 34 | `slip_digest/src/own_spelling.rs`: `resolved_friend_fn_template` 1623-1672, `home_namespace` 1680-1692, `fn_template_relative_sig` 1721-1750 | items 1 and 2 |
| 32 | `slip_digest/src/templ.rs`: `governing_kind` 30, `made_by_instantiation` 93-112; `slip_digest/src/keys.rs`: `all_instantiated` 804, `instantiating_class` 837-866; `slip_digest/src/units.rs`: `pattern_friend` 960, `representative` 1708, `first_read` 1726 | item 3 |
| 33 | `slip_digest/src/operands/ledger.rs`: `friend_of` 652, `match_span` 699, `pick_unique_span` 708, `tu_path` 724, `friend_head_spans` 781 | WP-3782 (pin move), item 4 |
| 7 | `slip_digest/src/own_spelling.rs`: `resolved_friend_has_inline_ns` 1565-1574 | K-b, K-l (pin move) |

These are audit §6 rows 16, 19, 20 and 21.

## Size and the migration

Item 1 is **M** (recorded where the friend is matched). Item 2 is **S** to **M**. Item 3 is **S** if the sparse map takes friends. Item 4 is a check. None blocks the namespace move on LLVM, where two `llvm::` friends are affected. On libc++, Slip over-refuses friends today.

## Design or implementation

| Part | Kind |
|---|---|
| 1 Resolution at the pattern | **Design question**: when is a qualified friend in a pattern matched at the definition and when per specialization, in Kiln and in clang? Slip needs the rule stated, then recorded. |
| 2 Target namespace and redeclaration | **Implementation**, if Kiln already decides it where it declares the friend. |
| 3 `instantiated_from` for friends | **Implementation**, plus one **question**: is a friend function defined in a class template (a hidden friend with a body) one entity per specialization in Kiln, as in clang, and does its row name the specialization? |
| 4 Head names | Confirmation. |

## What Slip does until then

By-name ties (over-pinning), a Slip copy of redeclaration matching that fails closed, and location-order matching of head names. Ledger rows 10, 32, 34 and 41 (7 and 33 retired by WP-218).
