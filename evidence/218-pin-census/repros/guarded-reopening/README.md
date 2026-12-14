# Guarded reopening, macro arguments

`dep/lookup.h` stays read-only. The owned opening in `main.cpp` moves from `legacy` to `acme`. `IDENT` forwards the qualified call name and its unqualified type argument. The projected image in `post.cpp` compiles without additional declarations.

On Slip `51c5046f3` and Kiln `6c57c29bc`, the dry-run pins both `legacy::detail::f(legacy::detail::S)` and `legacy::detail::S` as `spell_rejected:admit_image_lookup_failed`, even with D-1. The namespace counterfactual tries to rehome the entire `detail` namespace. Kiln rejects the wholly retained guarded opening as `NotPlainText`. Both physical sites are macro arguments and D-1 offers no rung. Replace `IDENT(detail::f(S{}))` with `detail::f(S{})` to exercise the corresponding file-tier sites. D-1 post-certifies both and moves both keys in that case.

On the same pre-image, `RequalSession::with_retained_openings` for the single owned opening followed by `respell_admissible_projected` returns `Ok([acme, detail])` for the call and the type, both inside and outside the macro argument. The query also certifies their landings. The probe test checks those four answers.

```sh
clang++-19 -std=c++17 -fsyntax-only main.cpp post.cpp
g++ -std=c++17 -fsyntax-only main.cpp post.cpp
cargo test -p slip_refactor --test relocate_render wp218_lookup_over_a_guarded_reopening
```
