# An overload found only at instantiation is lost behind a forwarder

`run.py <slip binary> <label> [case...]` runs four small programs with and without `--site-ladders`,
compiles and runs each image with clang 19 and g++, and verifies the image on its own.

Case `base`, policy `stay legacy::call`, `stay legacy::A`:

    namespace legacy { struct A {}; }
    namespace legacy { template <class T> int f(T) { return 4; } }
    namespace legacy { template <class T> int call(T x) { return f(x); } }
    namespace legacy { inline int f(A) { return 9; } }
    int main() { return legacy::call(legacy::A{}); }

| Main 427657330 | Result before | Result after | `slip verify` on the image | Published |
|---|---|---|---|---|
| ordinary driver | 9 | 9 | no edit | nothing |
| `--site-ladders` | 9 | **4** | `not_verified` | yes, gate `unverified: 1`, `rejected: []` |

Both `f` move. The forwarder `using ::acme::f;` goes in after the template, so the kept template sees only
the generic `f`. `f(A)` was found by argument-dependent lookup in `legacy` when `call<A>` was instantiated;
it is now in `acme`. The verifier reports `derived_changed` (`DeclRefExpr`) on the body of
`legacy::call<legacy::A>`, and the publication gate does not count that as a rejection.

Two neighbours are also `not_verified` and published, with the right result: the same program where `A` moves
too, and the one where `f(A)` is declared before `call`. So `unverified` alone does not tell them apart.
