# Kiln request — ABI owner for namespace-scope initializer calls

WP-4544 provides `kiln_abi::call_spelling_uses_dependent_lookup`.
Slip passes a function or template pattern owner when it has one.
Namespace-scope initializers currently get Kiln's conservative
unknown-owner result, which can retain a spelling distinction even when
both initializers call the same function. Reproduced at Slip WP-291's
Kiln pin `2b452ab4e`.

Please expose an explicit ABI owner for a namespace-scope initializer
expression, using its variable or translation unit as appropriate. Slip
needs to pass the recorded owner to the accessor or use a typed accessor
that already accounts for that context.

```cpp
namespace n1 { int f(int); }
namespace n2 { int f(double); }
using n1::f;
using n2::f;
#ifdef B
int v = n1::f(1);
#else
int v = f(1);
#endif
```

Both modes compile with `clang++-19 -std=c++20 -fsyntax-only`. Both call
`n1::f(int)`. Slip's differ test reports exactly `changed v`, which is the
conservative result required by the current accessor. The same difference
appears with one using-declaration for a function and one for an object.

The permanent pairs are `expr-several-candidates` and
`expr-found-through-using` under
`crates/slip_digest/tests/equal/_/`. The dependent-base call in
`differ/ExprNode/CallExpr.bits-dependent-callee-lookup/` is the
ABI-changing control.

## Resolved by Kiln WP-4703

At `cde78532c`, `call_spelling_uses_dependent_lookup_in` accepts the
recorded variable as `CallSpellingContext::Owner`. Kiln classifies the
plain variable's initializer as contributing no signature bytes. Its
separate ADL accessor also returns false for the scalar argument in both
spellings. WP-326 verifies both initializer pairs and retains the
dependent-base signature evidence.
