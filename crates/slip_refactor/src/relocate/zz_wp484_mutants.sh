#!/usr/bin/env bash
# Review probe (WP-484 r3). Run from the repo root on probes/review-322r3.
# Applies one mutant at a time (crates/slip_refactor/src/relocate/zz_wp484_mutate.py),
# runs `cargo test -p slip_refactor --lib -- wp484`, and reverts.
#   MC MD ME   closure accessor mutants (F1): killed at 4f45517f9 by
#              wp484_accessor_resolves_closure_owners_in_params_and_templates
#   MG1 MG2    guard bypasses from r2 (F3): killed by the structural guard
#   MG3        `let WrittenRef { ref enclosing, .. } = *r;` in rows.rs: SURVIVES the guard
#   MG4        `let WrittenRef { mut enclosing, .. } = *r;` in rows.rs: SURVIVES the guard
#   MG5        `WrittenRefs::text_owner(&ast.written_refs, e)` / `Ast::closure_owner(ast, e)`
#              (fully qualified calls) in rows.rs: SURVIVES the guard
#   MF4        parameter_carrier never attaches a ParmVar: killed (F4 pin among others)
#   MF MG MH   Unattached-arm mutants (F4): survive; the arm is unreachable while every
#              ParmVar text_owner keeps has a function ctx (pinned by
#              wp484_parm_var_ctx_is_always_function_including_explicit_instantiations)
set -u
for m in MC MD ME MG1 MG2 MG3 MG4 MG5 MF4 MF MG MH; do
  echo "=== $m"
  python3 -I crates/slip_refactor/src/relocate/zz_wp484_mutate.py . "$m" || continue
  cargo test -p slip_refactor --lib -- wp484 2>&1 | grep -E '^test .*(FAILED|ok)$|test result|panicked at|raw `'
  git checkout -q -- crates/slip_refactor/src/relocate/holder.rs crates/slip_refactor/src/relocate/requalify
done
