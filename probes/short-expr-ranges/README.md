# Short expression ranges observed in script call edits

Two minimal C++20 reproducers where `ExprExtents::written_extent` yields a
range that omits part of the written expression, observed via Slip's
script transform interface (`crates/slip_script/src/kiln_subject/calls.rs`):

## 1. `new_nested_template_id.cpp`

`new B<Id<21>>` without an initializer ends inside the split `>>` token
(after the first `>`).

- In `f(new B<Id<21>>)`, the argument delimiter guard in `expr_range_tier`
  (`expanded_kinds_around`) sees `)` after the `>>` token and accepts the
  argument as editable, while `file_range_of_tokens` covers only
  `new B<Id<21>` (leaving the trailing `>` behind).
- Replacing the argument with `nullptr` yields `f(nullptr>)` (`not_parsed`).
- Swapping arguments in `f2(a, new B<Id<21>>)` yields `f2s(new B<Id<21>, a>)`
  (`not_parsed`).
- Replacing the call `idp(new B<Id<21>>)` with `copy(arg)` yields
  `new B<Id<21>;` (`not_parsed`).
- Control: `new B<Id<21>>()` (with initializer) has the full range.

## 2. `member_call_on_braced_temp.cpp`

A member call whose receiver is a braced temporary of a class with
constructors (`C{C{}}.m()`, `C{(C{})}.m()`) has a call extent that starts
inside the temporary (`C{}}.m()` or `(C{})}.m()`), omitting the leading `C{`.

- Because a call expression is not checked by the call-argument delimiter
  guard, `extent_of(call)` is editable.
- Wrapping the call (`replace(call, cat("wrap(", copy(call), ")"))`) yields
  `C{wrap(C{}}.m())` / `C{wrap((C{})}.m())` (`not_parsed`).
- Control: `C((C{})).m()` and aggregate `G{G{}}.m()` have the full range.
