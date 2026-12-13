# Counterfactual kind-35 pair folds

Apply `trace.patch` with `git apply --unidiff-zero` in a scratch checkout of Slip `ee2a102487f8044841a91ed82061388ed1b0b0be` and its measured Kiln `b2f3c93318877aee8810936062fa7416e21bbe7b`. Build `slip_refactor`, `slip_reduce`, `slip_exec`, and `slip_kiln`. Link `scan.rs` against the scratch `slip_refactor`, `slip_model`, `slip_exec`, and `slip_kiln`. Link `replay.rs` against the scratch `slip_reduce`, `slip_model`, and `slip_exec`.

```sh
SLIP_S6_AUDIT=1 ./scan "$MEASUREMENT_STORE" 2> s6-scan.tsv
./replay "$MEASUREMENT_STORE" 5 \
  d15887cde2468208b400fed78f2596d378ec5fd14be597ca68c8009e80c53582 \
  89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461 \
  s6-scan.tsv > s6-fold.tsv
python3 evidence/200-root-census/s6-counterfactual/summary.py s6-fold.tsv \
  evidence/200-root-census/propagation/hub/propagation.tsv \
  evidence/200-root-census/propagation/hub/propagation.log.gz
```

The scan reads the retained survey and reparses its original 151 commands. It compares every observer's kind-35 file rows against the original bytes and verifies each recorded input by path, size and digest. Kiln resource inputs may be under another checkout's `kiln/resource/`, so their identity uses the path within that directory and still requires the recorded size and digest. The audit visits the collector's raw sites before its normal coalescing, then merges their results per pair. This accounts for multiple uses and both directions of the same pair. It records `SpecRef` and keyed `SubstRef` selections normalized to the pattern entity, and preserves matches when the same entity was reached through a different using-shadow. Already-recorded token-less kind-7 rows remain in the original survey.

The `selection` fold retains a keyed pair if a candidate was selected at any of its raw sites. This intentionally treats missing observations as proven zero. It also retains the original round-five refusal pins, fixed-endpoint ordinary seeds and other facts, and gives a fold-only upper bound at this basis. It does not forecast verified movers or imply the current Kiln pin has complete selection coverage.

The `arity` fold removes a pair only if every raw witness has a typed unary or binary form with a different arity from its fixed-arity nonmember operator candidate. It accounts for the extra postfix increment/decrement argument. Variadic, defaulted, pack, unrecognized, and ambiguous syntax conservatively retain their pair, as does any observed selection. Both folds validate the original basis before filtering. An excluded pair drops its original `OrdNs` hard constraint and the corresponding check, with all other checks still running.

The summary gives newly moving owned units, any prior movers lost, and reasons for the cohort's remaining stayers. Graph reach and strongly connected components use the same four pair-rule classes as the earlier replay. The safe successful-run records to publish are `s6_pair`, `checked_observer`, and `scan_complete` from the scan plus the fold TSV and summary. Inspect error lines before publication because they may carry local paths.

## Hub readback

The [retained slice replay](https://github.com/christopherfretz/slip/tree/6e42b9318/evidence/200-root-census/s6-counterfactual/hub)
checked all 151 observers and reproduced the baseline of 1,344 owned movers.

| Variant | Owned movers | Newly moving | Prior movers held | Kind-35 pairs kept | Stayers in the 1,137-unit cohort | Largest remaining ordinary component |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Selection | 2,473 (87.2%) | 1,129 | 0 | 149 / 4,345 | 32 | 8 |
| Arity | 1,454 (51.3%) | 111 | 1 | 3,874 / 4,345 | 1,026 | 557 |

The arity variant's newly held prior mover is `llvm::raw_string_ostream`
(`086cd1285613e82b4ac927cae27210cc83ff02292305014090cb1b54c00723ae`).
The replay records the holding rule as S4 `adl:h_op`. Its net gain
is 110. The selection variant retains nine cohort pins and has 17
remaining cohort stayers with an S4 `adl:h_reach` first witness.

WP-5165 can provide the per-candidate negative evidence through a
complete per-site selection account. The site identity must cover the
exact written occurrence and its linked instantiation and substitution
sweeps. The account needs keyed selections and actual ordinary and ADL
routes, and should distinguish verified builtin or no-instantiation
answers from an incomplete sweep. Slip retains the definition-set
hold wherever any relevant observer or occurrence lacks that evidence.

The arity-only filter can be evaluated independently using Kiln's typed
operator occurrence and the candidate's fixed nonmember parameter count.
A defensible implementation skips a kind-35 contribution at its raw site
only after proving that arity mismatch. It retains ambiguous operators,
defaulted, variadic and pack parameters, and each pair with any remaining
possible occurrence. The replay exercises the fold only. Both variants
still need complete Map, Clang and Verify results to measure verified gain.
