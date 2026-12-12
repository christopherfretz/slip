# Kiln probe: keys formed only by a discarded candidate

`repro.cpp` is the reduced shape of `llvm::timeTraceProfilerBegin` in LLVM's
`lib/Support` (the call in `TimeTraceScope`, reached from
`FileOutputBuffer.cpp`). `clang++-19 -std=c++17 repro.cpp && ./a.out` exits 0.

## The C++

Two overloads of `legacy::begin`: one takes `ref<std::string()>`, the other
`ref<Meta()>`. `ref<R()>`'s converting constructor is guarded by
`std::enable_if_t<std::is_convertible<std::invoke_result_t<C &>, R>::value>`.
The call passes a lambda returning `std::string`. Trying the `ref<Meta()>`
candidate instantiates `std::is_convertible<std::string, Meta>`. The
instantiation succeeds and its value is false, so the `enable_if` fails and
overload resolution discards that candidate. The call picks
`begin(const char *, ref<std::string()>)`.

## The key Kiln forms today

The instantiation is a key of the translation unit, for example `bindings in
the base-clause of is_convertible<std::string, legacy::Meta>`, with the cause
`unaccounted substitution/unaccounted`. Nothing on it says that only a
candidate overload resolution discarded formed it.

## Why Slip cannot judge it

Relocate `legacy` to `acme`, moving `begin(const char *, ref<Meta()>)` and
keeping the other overload, so the overload set is split across the two
namespaces. The call stays written as `legacy::begin`, and in the post-image it
no longer tries the moved candidate. The chosen callee is the same in both
images, and so is every outcome. The `is_convertible` key, though, is in the
pre-image only.

Slip's verify refuses the outcome tier on any key that is on one side only
(rule R4). A one-sided key can mean a candidate that appeared or vanished and
could have changed the call. Slip cannot tell this key from that case without
deciding overload viability itself, and that is Kiln's to say. The observer
stays indeterminate.

## The record needed

**A mark on a key formed only while trying a candidate that overload
resolution discarded (non-viable), naming the call it was tried for.**

With the mark, verify can treat such a key as evidence quality, not a gate,
provided the chosen callee and every outcome are proved equal.

## The contrast that must still show

A viable candidate that appears or vanishes must not carry the mark. For
example, give `Meta` a constructor from `std::string` and make the two
overloads differ in a second parameter (`int` against `long`). The
`ref<Meta()>` candidate is then viable and only loses to the other. Its keys
are one-sided when the set is split, and verify must still refuse them.
