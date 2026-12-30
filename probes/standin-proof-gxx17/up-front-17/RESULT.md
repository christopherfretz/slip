run E: tool cfa64bed99718a46bd62c78bf0bd8a6ae487d266+38c92b59f27ed2e766bce5ccff265cf578a61fb8 tree 148fa19604a3ed3ec9f78b6e6cc3e51d4d122b2e UNREVIEWED; gnu++23, g++ 13.3 / libstdc++ 13, full destination, closed world, --outcome-digest only, no compiler asked; proposed 857 of 861; readers accepted 101 of 104; published n; records x digest (equal / equal in core / different / unknown): accepted 5/0/0/0, undecided 94/5/0/0, refused 0/0/0/0; decided by the records alone 0, by the digest 101 (of them over the records 0, by the stringized-text rule 2 readers / 23 rows), by a compiler 0; conflicts 0, gaps 282 (282 roots); wall 903.15 s, peak memory 12.38 GiB

## Run E — UNREVIEWED

Exit 1 (`conflicts`). No patch was published, so no image was built, linked
or tested. All 104 readers parsed. The final list accepted 101 and refused
3. The three refusals had **seven live rows that differed only in
`spelled_text`**. All three also had verification findings that prevented
the stringized-text rule from accepting them.

### Summary counts as written

| Field | Value |
|---|---|
| `decided_by_digest_over_records` | 0 |
| `accepted_spelled_text` | 2 readers, 23 rows, 23 items |
| `waived_name_text` | absent |
| `digest_unknown_reasons` | `[]` |
| `decided_by_records` | 99 |
| `decided_by_digest` | 99 |
| `not_decided` | 5 |
| `decided_by_compiler_equal_rows` | 0 |
| `decided_by_compiler_differing_rows` | 0 |
| `front_end_reading_only` | 101 |

The 99 readers in `decided_by_records` are also in `decided_by_digest`.
Records independently accepted 5 of them, and the digest was equal on
all 99. None relied on records alone. The five readers in `not_decided`
also appear as refused in `unconfirmed`. The rule accepted two of those
five. The headline counts 99 equal plus those two. The final counts
come from `conflicts.json` and agree with the three readers in
`publication.rejected`.

### Why the seven rows did not qualify

[rows.tsv](rows.tsv) lists every unequal live row for the three refused
readers by function, file and offset. Each reader had records undecided
and digest `equal_in_core`. The only differing component of each function
was `spelled_text`. There was no `name_text`, `position` or other change.
All five core readers had `verify.outcome_digest.literal_table = 1`.
Outside live rows the digest gave counts only. SarifTest had 3 non-live
additions and SourceManagerTest had 4 additions and 1 removal.

The tool reports “equal in core but for spelled_text” for each refusal.
It gives no separate explanation of why the rule skipped it. The following
is a reading of the measured tree and the stored judgment.

In `crates/slip_cli/src/migrate_run/sweep/control/conflicts/overrule.rs`,
`Judged::changed_texts` (lines 46–50) requires every rejection row in the
emitted-reader branch to have reason `unverified`. Each of the three
readers has rows with reason `finding` in
`site_ladders.judged_control.unpublished.readers`. All 154 such rows in
DiagnosticTest, 143 in SarifTest and 239 in SourceManagerTest have that
reason. This makes `alone` false. The branch returns before the separate
`by_proof` check. In `waive.rs`, `Waived::by_class` requires `alone`.
That condition is enough to block all three even though every listed
item is in class `proof`.

### The final list

[items.tsv](items.tsv) gives all 282 items in tool order with the original
ID, order, class, label, kind, all readers, witness and exact message.
Every item has class `proof`, label `gap` and order 1. Only the three
readers below appear. Each has one `digest_different` item in addition
to its findings.

| Reader | Changed | Removed | Added | DerivedChanged | DerivedIndeterminate | digest_different | Total |
|---|---:|---:|---:|---:|---:|---:|---:|
| DiagnosticTest.cpp | 147 | 2 | 2 | 1 | 2 | 1 | 155 |
| SarifTest.cpp | 139 | 2 | 2 | 0 | 0 | 1 | 144 |
| SourceManagerTest.cpp | 229 | 3 | 3 | 1 | 3 | 1 | 240 |
| Unique roots | 269 | 3 | 3 | 1 | 3 | 3 | 282 |

The reader totals overlap. Of the 282 roots, 109 name one reader,
89 name two and 84 name all three. Counting only the witness gives
71, 144 and 67 respectively. All 240 Run D IDs remain, with 42 new IDs.

### Every change from UNREVIEWED Run D

[readers.tsv](readers.tsv) compares all 104 readers with
[Run D](../up-front-16/RESULT.md). Every records verdict, differing-record
count and stored outcome digest matched D. E omitted the compiler
comparison on every reader. The 99 equal readers stayed accepted.
D's compiler found all 99 equal. The other five readers were undecided
by records and equal in core in both runs.

| Reader | Live spelled rows | D compiler | D result | E result |
|---|---:|---|---|---|
| CharInfoTest.cpp | 16 | Strings only | Accepted | Accepted by stringized-text rule |
| DarwinSDKInfoTest.cpp | 7 | Strings only | Accepted | Accepted by stringized-text rule |
| DiagnosticTest.cpp | 1 | Strings only | Accepted | Refused |
| SarifTest.cpp | 1 | Equal | Accepted | Refused |
| SourceManagerTest.cpp | 5 | Differs | Refused | Refused |

### Measurement

Both parents are unreviewed. The local merge retained both sides of the
test-module list in `crates/slip_cli/tests/migrate_run/outcome_digest.rs`.
Kiln was `6aade788819d7e9e2cf45f2f580e92d12b118a01`. One release build,
fresh store, Clang Basic into LLVM, four slots, 9 GiB budget. The database,
318 owned file snapshots, compiler wrapper and four stays matched D.
The recorded invocation matched after changing work directories and
replacing `--outcome-digest first --cross-check-compiled` with
`--outcome-digest only`. Judgment 2 of plan 1 supplied the final rows.
CPU time including children was 3,525.18 s. Peak memory is the maximum
of one-minute samples of pool usage less inactive file pages.
