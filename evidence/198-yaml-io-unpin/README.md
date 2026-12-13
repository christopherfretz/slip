# YAML IO single-pin counterfactual

This diagnostic branch starts at the measured identifier-inclusive M-4
head `2639bced7` with preview Kiln `55ba241ca`. Set
`SLIP_PROBE_YAML_IO_UNPIN=1` throughout the usual judged
`lib-support-slice` target run, with the same parameters as the M-4
control at `2639bced7`. Use a separate store and keep the run.

The knob suppresses `declarator_placement_unknown` at exactly five
tier-0 spans in YAMLTraits.cpp when their sole moving pin is the
`llvm::yaml::IO` unit key. The member declarators remain as written.
All other claims, pin rules and image judges run normally. Look for
`yaml-io-unpin` worker-log rows, and compare the disappeared pin key
and any newly adopted keys per round. Capture the ordinary Clang and
Verify outcomes, including every compiler rejection, and the owned
mover count separately from the TU verification counts.

This is a counterfactual for the pin, with no placement certificate.
A refused plan, a compiler error or a changed digest is evidence
about the missing edits and constraints, even if a fold gains movers.
