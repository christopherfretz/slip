# Ladder slice evidence

`ladder-slice-bf78df7a5.json`: one hub run of `cargo xtask corpus target run lib-support-slice --site-ladders --judge-rounds 10` at bf78df7a5 (LLVM 19.1.7, 157 units, 3,089 owned entities). Result: moved 0/3089, wrong 0, stop reason `verify_rejected`, 9 judge rounds, 858 pins.

Fields: `site_classes` (final class counts), `passes` (per judge pass: evidence rows by blame, sites and units refuted, rejected readers, top diagnostics per blame class, evidence rows by the class of the blamed site), `pins_by_pass`, `repairs_by_pass`, `withdrawal`, `pass0_refuted_targets` (every distinct site refuted in the first pass: file, byte range, class, readers, top diagnostics), `last_pass_residual`. Paths are relative to the LLVM source root; quoted names in diagnostics are replaced by `X`.
