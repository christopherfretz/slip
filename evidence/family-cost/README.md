# WP-552 family cost replay

Use the release dependencies of the measured Slip build. This tool opens files read-only, without a store lock. Give it a retained first-sweep control, before any pin replan. Use the hash from the control judgment, not the failing file withdrawal.

```sh
FAMILY_RUSTFLAGS='-C lto=thin' bash evidence/family-cost/build.sh /path/to/target/release/deps /tmp/family-cost
/tmp/family-cost "$STORE" "$CONTROL_OVERLAY" > /tmp/families.tsv
grep -E '^(seed|missing_seed|round|result)' /tmp/families.tsv
```

The store must contain `basis.1`, the control's overlay, plan, transform, survey shards and fact blobs. A unique overlay prefix suffices. The default survey is the qualified survey if present, otherwise map.0. Set `SURVEY=map.0` to select it explicitly. A different computed basis is an error. This checks the policy, observers, stays and basis parts. No sources, post-parse, compiler or write access are required.

By default, run four independent questions. Select the three named AArch64 units, the recorded llvm::Intrinsic namespace subtree, StringLiteral and StringRef from the structured namespace and designator inventory. Only moving keys add cost. To replay a rejected bundle instead, append one file of full lowercase key digests per batch, one digest per line. The selection of a question is the only part that names entities by spelling. A missing seed is reported explicitly.

The tab-separated output lists declarations, physical links by kind, atomic groups, newly broken recorded lookups by file and byte, and the proposed key additions. Each lookup includes route records and both co_location and smallest_tie answers. A break means the row was live under the initial mover set. Previously broken rows do not vote. Each round adds ties simultaneously until the set stops changing. A key is counted at its first cause. An unresolved break remains in still_broken. The cap printed is floor(owned / 100), before any rounding minimum.

Compare two costs. `replan` measures the recorded physical links, active atomic groups, unsplit name families and newly broken lookups, allowing a new plan to recut namespace openings. `with_writes` also propagates the subjects of active namespace-opening replacements in the retained edit set, the extra constraint when those writes must be removed together. Neither number is a verdict. Neither predicts any new lookup or edit that only a reparse or replan could discover. The retained edit set does not record every discarded proposal or the transient per-worker .written tables.

In a one-reader fixture with eight movers sharing an opening, a StringRef pin breaks the HOp row at the equality expression. The recorded ADL route proposes the namespace-scope operator. The next iteration has two keys and zero broken rows. Closing the shared opening as well reaches all eight. The AArch64 and Intrinsic selections find three and two keys respectively before closing that opening.

An unpublished run can retain overlays without any EDTS. In that case the tool selects the plan by unique prefix (`PLAN` if needed) and uses the transform recorded in map.1, or a unique stored transform (`TRANSFORM` if needed). It matches opening sites to overlay replacement spans and counts their moving units. Map atomic groups count only when every member matches the exact span and post-image bytes. The trace prints map coverage and the number of partial or copy observations omitted. This is a reconstruction, with no claim about transient groups created only by the judge. The lookup comparison still uses the same digest-checked survey. The two local controls give the same lookup breaks and family counts with and without EDTS.
