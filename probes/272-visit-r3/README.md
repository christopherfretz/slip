# Probe 272: std::visit alias substitution refuses the outcome tier

`t.cpp` uses `std::visit` (libstdc++ 14 `<variant>`) and one function in `namespace llvm`.
`run.sh` migrates it `llvm -> mason` closed-world (the patch is `expected.patch`), then verifies
the overlay image as the corpus harness does (`verify --overlay <id>`, round 1).

## Observed (Kiln 3bfc1ab)

- 14 `derived_indeterminate` findings, all substitutions in `<variant>` (alias and base-clause).
- `outcome_verdict: not_verified`. The outcome tier refuses at R3 on key
  `3f7f4fb3...`, `bindings in alias std::__detail::__variant::__visit_result_t<type-parameter-0-0, type-parameter-0-1...>`,
  causes `unaccounted spelling/converted-argument` and `unaccounted spelling/decltype` (pre image).
  That key's digest is equal in both images.
- With R3 set aside (a local mutant only), the file is `verified_by_outcome`: R3 is the only refusal.

The cause is the alias's root type: a canonical dependent specialisation
(`std::invoke_result_t<_Visitor, std::__detail::__variant::__get_t<0, _Variants>...>`) whose value
argument `0` is converted, with no written argument list (digest-kinds rule 12), and
`__get_t`'s `decltype(...)` read as a `DependentDecltype` with no written operand.

## Expected Kiln answer

For a dependent alias template specialisation whose canonical arguments are converted, keep the
arguments as written (the `0` and the `decltype` operand of `__get_t`), as Kiln does for
non-dependent specialisations (`underlying` + written args). With that record, the
`__visit_result_t` alias unit carries no `spelling/converted-argument` or `spelling/decltype`
cause, and this file is `verified_by_outcome`.
