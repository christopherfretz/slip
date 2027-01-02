# Kiln request KO2 — the type in the recorded value of a `const` array is that of the array the evaluator met first

- Filed by: WP-1119
- Read at Kiln `4e74e6cc8194` (Slip's pin)
- Kiln text: `ByteImage::ty` (`kiln_ast/src/consts/value.rs:592`): "The aggregate's canonical, cv-unqualified type", and
  above it that the form is canonical so "that equal values have equal images"; `spec/ast.md` §29.6, of `odr_uses`: the
  option turns a recording on.

## Minimal C++ repro

C++17, no include:

```cpp
struct S { int m[3]; };
template <class T> int f(T, S *s) { const int &n = s->m[1]; return n; }
constexpr int a[3] = {1, 2, 3};
int g(int i) { return a[i]; }
```

Parse it twice, with `ParseOptions::odr_uses` off and on, and read `ByteImage::ty` of the value of `a`.

## Observed

| `odr_uses` | `ty` in the value of `a` |
|---|---|
| off | `const int[3]` |
| on | `int[3]` |

The bytes, and everything else that Slip digests of the unit, are the same. Two causes meet:

1. `kiln_oven/src/ty.rs:1141`: a constant array is found again by its element, which `intern` strips of its qualifiers,
   and its bound (`const_arrays`). So `int[3]` and `const int[3]` are one entry, and its `q` is the type that was
   asked for first. `kiln_oven/src/value.rs:1588` writes that `q` into the image. It needs no option: in

   ```cpp
   struct S { int m[3]; };
   constexpr S s = {{1, 2, 3}};
   constexpr int a[3] = {1, 2, 3};
   ```

   the type in the value of `a` is `int[3]`, and with the last two lines exchanged it is `const int[3]`.
2. With `odr_uses` on, the end of a full-expression in a template's definition asks
   `usable_in_constant_expressions` of each variable queued there (`decide_odr_pattern_vars`,
   `kiln_sema/src/odr_uses.rs:408`). For the reference `n` that evaluates its initializer, which a parse without the
   option does not do. The evaluator so meets `S`, and the `int[3]` in it, before `a`.

## Expected

The type is the same whatever was evaluated before: `int[3]` in all of them, as the text of `ty` says. That alone makes
the two parses equal. Is anything else that stays in the unit able to change by the evaluation in 2?

## Why Slip needs it

Slip digests the value of a constant with its type. The judge parses a reader with `odr_uses`, for the directives that it
proposes, and compares it with a map that was made without. A reader with both of the above is so without a verdict
in every run until WP-1135. The outcome digest writes the same type (`kiln_sema/src/outcome/value.rs:120`).
The edit of a migration can also exchange the two evaluations, and then a unit that did not change reads as changed. Both only refuse: no wrong
acceptance is known.

Since WP-1135 a run makes the map with `odr_uses` too, so Slip no longer compares across the option there. The request stands for the exchanged
evaluations (`gap_wp1135_an_edit_exchanges_two_evaluations`).

Slip has no workaround for those: it does not repair the type.
