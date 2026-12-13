# WP-436 with C-1 and Kiln O1

Use Slip `21cac6cbb` as the matched control. It merges C-1 `5a0da590b`
with the WP-433 compatibility changes from `112b5f894`. The candidate
adds WP-436 `fd38a4512`. Both use Kiln tree
`63663a4e3429e73f4946c775fd5343c0d630ff15`. On the hub, check out
Kiln `ce4823440e4703392730a557c10a6f50f8853394` in both Slip worktrees.
The local build uses the same tree from `2c4f05968`, made by merging
Kiln `231d42a34` and `735df7214` and taking the latter's version of the
conflicting `crates/kiln_driver/tests/ns_requal_in_place.rs`.

The [original q1 sources](https://github.com/christopherfretz/slip/tree/6c9ff584f/probes/k166-o3-repros/q1-split-redecl-unwrapped-opening)
produce one `cond_imbalance` refusal and three
`kiln_qualifier_unstable@with_retained_openings` site refusals on the
control. The first round pins three entities and the second emits no
overlay. The candidate moves all three in one round with zero pins and
zero refusals. Clang 19 compiled, linked and ran both source images,
and Slip verified the candidate strictly.

For the lib-support-slice comparison, preserve round-one `pins-explain.1`
and the reduced edit set. Dump the edit set with the measuring binary,
then join pin keys to the reports containing the spell code and session.

```bash
slip dump path/to/round-1.edts > round-1.edts.json
python3 evidence/185-c1-o1/count-pin-subcodes.py round-1.edts.json \
    --pins-explain path/to/pins-explain.1
```

The [historical O1 evidence](https://github.com/christopherfretz/slip/tree/f944c3ac3/evidence/m166k)
used C-1 `4f6460b00`, the same WP-433 compatibility changes and the same
Kiln tree. Its round-one edit set has 423 distinct pin keys. The exact
`spell_rejected:kiln_qualifier_unstable@with_split_segments` label occurs
on sites pinning 176 keys. It is the sole cause for 154 of those keys.
Grouping the same site rows by their displayed entity instead gives the
brief's 135 of 336 names. The complete key census is in
`historical-round-1-key-count.json`.
