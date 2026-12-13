# Propagation through the shared WP-5229 cohort

Apply `trace.patch` with `git apply --unidiff-zero` in a scratch checkout of Slip `ee2a102487f8044841a91ed82061388ed1b0b0be`. Build and link `../replay.rs` against that checkout's `slip_reduce`, `slip_model`, and `slip_exec` as in the parent README. Run against the original retained store and the three roots in `roots.txt`.

```sh
./replay "$MEASUREMENT_STORE" 5 \
  d15887cde2468208b400fed78f2596d378ec5fd14be597ca68c8009e80c53582 \
  89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461 \
  evidence/200-root-census/propagation/roots.txt > propagation.tsv 2> propagation.log
python3 evidence/200-root-census/propagation/summarize.py propagation.tsv propagation.log
```

The patch records the fold's distinct ordinary-lookup and same-side ties at the baseline. A typed `h_reach` row yields a directed edge from each keyed bringer to its keyed function. Each such row must have exactly one ADL route. The other S4 arms have disjunctive routes and can require more than one unit in a repair. Their first per-rule witness links are reported separately for each single-pin fold, without the final ledger's three-link cutoff or first-rule choice.

The analysis checks the exact basis and all three 1,137-unit sets. It reports internal pair counts, reachability across those pairs, and the individual single-pin fold witnesses. Edge-removal columns measure reachability in the recorded pair graph. Their counts do not predict a verified migration image. The logs carry digests, rule names and counts only.
