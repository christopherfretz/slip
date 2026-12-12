ir-small evidence for WP-421 (#231): `corpus target run ir-small --keep --no-tests` at d8a6b1377 (Kiln 54bcc2504).
Outcomes identical to main 7b93ca952: 314 units, verify_rejected 26, clang_rejected 2, clang_failed 2, unchanged 12, indeterminate 274, wrong 0; feedback stop no_eligible_pin, owned moved 27.9%.
Files: verify-report.json.gz (per-observer findings, binding_changes), summary.json.gz, ir-small.json.gz (target result), rounds/round-N.json, final.patch.gz, verify-observers.txt. Paths: $CORPUS = corpus root, $WORKSPACE = checkout root.

main-7b93ca952-ir-small.json.gz: the A side target result (main 7b93ca952, same Kiln). Its kept dir (verify report) is gone; the B side reproduced identically on rerun.
