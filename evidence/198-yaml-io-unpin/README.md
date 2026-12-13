# YAML IO single-pin counterfactual

This diagnostic branch starts at the measured identifier-inclusive M-4
head `2639bced7` with preview Kiln `55ba241ca`. Use the same judged
`lib-support-slice` parameters, a separate store, and keep the run.

The probe is active on this branch even if the worker does not receive
`SLIP_PROBE_YAML_IO_UNPIN`. Set it to `audit` or `0` to leave all
claims intact while logging the selection. It uses the EDTS file path and
pre-image digest, the exact five non-macro `declarator_placement_unknown`
spans, and the sole `llvm::yaml::IO` key recorded in round one. The
member declarators remain as written. Other claims and the normal
Clang and Verify judges are unaffected.

Round JSON preserves the diagnosis inside `requalify_refusals`.
`m4.rq.probe.yaml_io_map.*` records worker mode, input size and digest.
Each `m4.rq.probe.yaml_io_site.*` key records mode, lo/hi, reason,
tier, macro presence, exact-match bit and the pin keys. The
`m4.rq.probe.yaml_io_seen` and `m4.rq.probe.yaml_io_unpin` totals count
observed and suppressed claims. Compare the original pin and any newly
adopted keys, final owned movers, and every Clang or Verify rejection.

This is a counterfactual for the pin, with no placement certificate.
A refused plan, a compiler error or a changed digest is evidence
about the missing edits and constraints, even if a fold gains movers.
