# WP-208 D-2a judged readback

At Slip `6ea71191d` and Kiln `6c57c29bc`, the kind-35 forwarder path stopped
at round 14 on both targets. Every edit set was refused. No image went to
the final Clang and Verify gates. The ON mover counts are final fold plans.
The OFF controls used the same binary and converged.

| Target | OFF accepted movers | ON planned movers | OFF / ON rounds | OFF / ON plan time |
| --- | ---: | ---: | ---: | ---: |
| lib-support-slice | 1,417 / 2,837 (49.9%) | 1,428 / 2,837 (50.3%) | 4 / 14 | 656 / 1,997 s |
| SupportTests | 1,408 / 3,889 (36.2%) | 1,425 / 3,889 (36.6%) | 7 / 14 | 1,747 / 3,216 s |

[Slice ON store](https://github.com/christopherfretz/slip/tree/fb55fec5b),
[Slice OFF store](https://github.com/christopherfretz/slip/tree/65cd9a8bf),
[SupportTests ON store](https://github.com/christopherfretz/slip/tree/3f3e9140b),
[SupportTests OFF store](https://github.com/christopherfretz/slip/tree/d14b9fec4).

## Round-by-round

The two statement columns count physical occurrences. An occurrence is keyed
by declaration ID, lead/trail, file and insertion byte. “Gone” is the count
from the preceding round that disappeared or moved to a different position.
The four cause counts within that column are in order: `no_anchor`,
`not_declared_before`, `post_image`, and no recorded pair reinstatement.
The last group covers fold changes such as both endpoints landing on the
same side or a statement moving to another anchor. The published ledger
does not log the individual branch that removed those entries.

Bridge sites are unique physical file/offset pairs in `forwarders-explain`.
The pair columns count each holder/candidate pair at its first appearance in
the cumulative reinstatement ledger. Several pairs can share a statement,
and a refused pair can have no emitted statement. The “Judge” count is
statements flagged during an actual parse. The “Unchecked” count is
statements dropped without a parse when the loop had no progress left.

| Target | Round | Statements | Bridge sites | Gone (anchor / readers / post / other) | New `no_anchor` pairs | New `not_declared_before` pairs | New `post_image` pairs | Judge | Unchecked |
| --- | ---: | ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| Slice | 1 | 0 | 0 | 0 / 0 / 0 / 0 | 0 | 0 | 0 | 0 | 0 |
| Slice | 2 | 106 | 347 | 0 / 0 / 0 / 0 | 119 | 365 | 0 | 0 | 0 |
| Slice | 3 | 99 | 277 | 0 / 1 / 0 / 25 | 91 | 5 | 0 | 0 | 0 |
| Slice | 4 | 101 | 269 | 2 / 0 / 0 / 0 | 7 | 0 | 0 | 0 | 0 |
| Slice | 5 | 104 | 271 | 0 / 0 / 0 / 0 | 0 | 0 | 182 | 24 | 0 |
| Slice | 6 | 69 | 151 | 3 / 0 / 24 / 17 | 20 | 0 | 0 | 0 | 0 |
| Slice | 7 | 68 | 151 | 0 / 0 / 0 / 7 | 0 | 0 | 36 | 11 | 0 |
| Slice | 8 | 57 | 137 | 0 / 0 / 11 / 2 | 0 | 0 | 194 | 44 | 0 |
| Slice | 9 | 27 | 38 | 0 / 0 / 44 / 1 | 0 | 0 | 0 | 0 | 0 |
| Slice | 10 | 25 | 36 | 0 / 0 / 0 / 2 | 0 | 0 | 0 | 0 | 0 |
| Slice | 11 | 25 | 36 | 0 / 0 / 0 / 0 | 0 | 0 | 10 | 6 | 0 |
| Slice | 12 | 18 | 25 | 0 / 0 / 9 / 1 | 0 | 0 | 28 | 0 | 18 |
| Slice | 13 | 1 | 1 | 0 / 0 / 18 / 0 | 0 | 0 | 1 | 0 | 1 |
| Slice | 14 | 0 | 0 | 0 / 0 / 1 / 0 | 0 | 0 | 0 | 0 | 0 |
| Support | 1 | 101 | 292 | 0 / 0 / 0 / 0 | 183 | 615 | 0 | 0 | 0 |
| Support | 2 | 76 | 143 | 9 / 1 / 0 / 52 | 165 | 2 | 0 | 0 | 0 |
| Support | 3 | 71 | 132 | 0 / 0 / 0 / 14 | 0 | 0 | 0 | 0 | 0 |
| Support | 4 | 70 | 129 | 0 / 0 / 0 / 1 | 0 | 0 | 0 | 0 | 0 |
| Support | 5 | 71 | 130 | 0 / 0 / 0 / 0 | 0 | 0 | 0 | 0 | 0 |
| Support | 6 | 71 | 129 | 0 / 0 / 0 / 0 | 0 | 0 | 134 | 27 | 0 |
| Support | 7 | 42 | 50 | 0 / 0 / 27 / 10 | 0 | 0 | 0 | 0 | 0 |
| Support | 8 | 41 | 49 | 0 / 0 / 0 / 1 | 0 | 0 | 0 | 0 | 0 |
| Support | 9 | 41 | 49 | 0 / 0 / 0 / 0 | 0 | 0 | 13 | 7 | 0 |
| Support | 10 | 35 | 41 | 0 / 0 / 7 / 2 | 0 | 0 | 2 | 1 | 0 |
| Support | 11 | 34 | 40 | 0 / 0 / 1 / 0 | 0 | 0 | 31 | 18 | 0 |
| Support | 12 | 20 | 26 | 0 / 0 / 18 / 0 | 0 | 0 | 27 | 0 | 20 |
| Support | 13 | 1 | 2 | 0 / 0 / 20 / 0 | 0 | 0 | 4 | 0 | 1 |
| Support | 14 | 0 | 0 | 0 / 0 / 1 / 0 | 0 | 0 | 0 | 0 | 0 |

Totals for Slice and SupportTests, respectively:

- **No anchor, 237 / 348 pairs.** The real fold requires a unique containing
  W1 run for a lead insertion and an eligible preceding run for a trail
  insertion. The code also records this class when the emission seam
  refuses. The cumulative ledger does not retain which test failed.
  Examples losing a previously proposed anchor are Slice
  `FormatProviders.h` byte 4687 (`using ::mason::write_hex;`,
  `using ::mason::write_integer;`) and SupportTests `ADL.h` byte 2285
  (`adl_begin`).
- **Incomplete lead reader coverage, 370 / 617 pairs.**
  `not_declared_before` is the name recorded by the fold when the using
  declaration would be emitted into a file whose readers are not all in
  the witness set for that statement. The label supplies no finding about
  actual C++ declaration order. For example, the lead
  `using ::mason::hash_value;` at `ArrayRef.h` byte 16576 disappears in
  Slice R3 and SupportTests R2 with this recorded pair reason. Most of
  these refusals prevent emission, so they have no statement coordinates.
- **Post-image mark, 451 / 211 pairs.** Exact attempts drove 422 / 180.
  The last two fallback rounds reinstated the remaining 29 / 31 without
  an attempt. The following section separates their statement-level causes.
- **55 / 80 statement disappearances without a recorded bridge-pair
  reinstatement.** Examples include `ArrayRef.h` byte 761
  (`find_if`, `find_if_not`) on both targets and `APFloat.cpp`
  byte 125519 (`operator==`) on Slice. The ledger records the coordinate
  change or disappearance. It does not resolve the new anchor, same-side
  result or other reason for each instance.

## What Verify could attribute

The four actual attempts per target are numbered exactly in
`rounds/round-N.json`. For each, match `verify.forwarders.refused.<id>`
receipts and determinate finding keys in its Verify shards against the
physical statement's ledger entry and its holder/candidate pairs. A
typed message and a unique same-reader declaration ID and file/name join
give the first three columns. Some declaration IDs repeat at different
insertion sites, so receipt attribution with an ambiguous file/name join
stays in the receipt-only column. Even a unique declaration ID join may name
several physical occurrences.

| Target / round | Direct visible shadow refused | Route unavailable | Route omitted shadow | Receipt only | Comparison key | No receipt or comparison-key match | Total flagged |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Slice R5 | 1 | 3 | 0 | 12 | 0 | 8 | 24 |
| Slice R7 | 3 | 6 | 1 | 1 | 0 | 0 | 11 |
| Slice R8 | 0 | 0 | 0 | 0 | 0 | 44 | 44 |
| Slice R11 | 2 | 2 | 0 | 2 | 0 | 0 | 6 |
| **Slice total** | **6** | **11** | **1** | **15** | **0** | **52** | **85** |
| SupportTests R6 | 2 | 6 | 1 | 11 | 0 | 7 | 27 |
| SupportTests R9 | 1 | 4 | 0 | 1 | 1 | 0 | 7 |
| SupportTests R10 | 0 | 0 | 0 | 0 | 1 | 0 | 1 |
| SupportTests R11 | 0 | 0 | 0 | 0 | 0 | 18 | 18 |
| **SupportTests total** | **3** | **10** | **1** | **12** | **2** | **25** | **53** |

Bytes below are pre-image insertion offsets from the ledger. Diagnostic
line and column are post-image coordinates from the judged shard.
Statements render from the recorded lead/trail and original namespace.

- **Name unavailable at the insertion point.** Slice R5
  `Error.h@10870`, `using ::llvm::wrap;`, produces
  `Error.h:330:38: no member named 'wrap' in namespace 'llvm'`
  as the first diagnostic in 46 observers. SupportTests R6 has the same
  failure at `Error.h@36642`, post-image `1104:37`, in 88 observers.
  Slice R5 `APInt.h@73572` and both targets'
  `Alignment.h@4148` emit `using ::llvm::operator<;`. The
  corresponding first diagnostic reports no such member in 15 Slice
  observers at `APInt.h:2192:213`, 7 Slice observers at
  `Alignment.h:108:38`, and 20 SupportTests observers at the Alignment
  site. The reported error establishes that the target was unavailable
  there. The shard alone does not distinguish a later declaration from
  one moved out of the nominated namespace.
- **Direct visible function shadow refused.** Slice R7
  `Endian.h@1644`, `@2933` and `@4032` emit
  `using ::mason::support::endian::byte_swap;`. SupportTests R9
  `Casting.h@28285` emits `using ::mason::cast_if_present;`.
  The recorded check rejects at least one shadow whose kind, introducing
  declaration, hider or named-shadow chain does not meet the direct
  visible-function requirement. The receipt does not identify the failing
  subpredicate.
- **Using route unavailable.** Slice R5 `STLExtras.h@13292`
  emits `using ::mason::map_iterator;`. SupportTests R9
  `CheckedArithmetic.h@2640` emits `using ::mason::checkedAdd;`
  and `using ::mason::checkedMul;`. The route collector cannot establish
  complete ordinary/ADL bindings or map the written use to an editable
  physical range. The combined refusal does not name which of those
  checks failed.
- **Using route omitted a recorded shadow.** Slice R7
  `SwapByteOrder.h@2205` emits `using ::mason::sys::getSwappedBytes;`.
  SupportTests R6 `APInt.h@73572` emits `using ::llvm::operator*;`.
  An AST origin through the generated declaration exists, but the
  keyable route result contains no chain certifying that origin.
- **Receipt with ambiguous physical attribution.** Slice R11
  `MathExtras.h@23434` and `@24170` have
  `SaturatingAdd` refusals. SupportTests R9
  `Casting.h@27686` emits `using ::llvm::cast_if_present;` in
  addition to the opposite-direction entry at byte 28285. Shared
  names and repeated declaration IDs can prevent a unique statement-level
  subtype join even where the receipt is definite.
- **Determinate comparison implicated a pair endpoint or route holder.**
  SupportTests R9 `Parallel.h@7758`, `using ::llvm::parallelFor;`,
  intersects the changed `PerThreadBumpPtrAllocatorTest_ParallelAllocation_Test::TestBody()`
  holder. SupportTests R10 `ArrayRef.h@20819`,
  `using ::llvm::operator==;`, intersects a changed key in `Path.cpp`.
  This is the judge's attribution rule. It does not prove the using
  declaration was the sole cause of the digest change.

### The 44 and 18 statements without a keyed refusal

- In Slice R8, all 44 flagged statements have some observed shadows.
  Their observed target union equals the requested set in 26 cases and
  contains additional targets in 18. Examples are `APInt.h@73572`,
  `using ::llvm::operator!=;` and `using ::llvm::operator*;`.
  Six observers diagnose `YAMLParser.h:437:72: expected ')'` on this
  attempt, as in R7.
- In SupportTests R11, all 18 have some observed shadows. The same split
  is 15 exact and 3 strict supersets. Examples are both
  `using ::llvm::support::endian::read;` entries at
  `Endian.h@2194` and `@15000`. One observer still diagnoses
  `YAMLParser.cpp:608:6: reference to 'yaml' is ambiguous`, as it did
  in every SupportTests attempt.

A union of observed targets can hide a missing or compromised reader.
[`Image::refusals`](../../crates/slip_cli/src/migrate_run/forwarders.rs)
first takes exact refusal receipts, mapped diagnostic carets and
determinate-key hits. Only when that set is empty does it refuse incomplete
reparse coverage, lack of an exact using observation in every expected
reader, or compromised verification. The archives lack the per-statement
diagnostic and coverage decisions from that call. The 44 and 18 counts are
for the remaining attribution bucket. The available records cannot assign
one reason from that bucket to each statement.

## Why ordinary spelling stayed blocked

The bridge-site/refusal join used the same pre-image file and byte
coordinates and included every round. In both targets it found **zero**
same-round overlaps with `admit_image_lookup_failed`. Each target
had one overlap with `anchor_unnamed`, at `STLExtras.h`
`58393..58418` (`array_pod_sort_comparator`, Slice R9 and
SupportTests R12).

Kind-35 forwarders serve ordinary lookup. The spelling ladder's
[`admit_moved`](../../crates/slip_refactor/src/relocate/requalify/spell.rs)
tests a destination namespace path with Kiln's namespace counterfactual.
Its failed moved-image lookup records `admit_image_lookup_failed`.
That projection does not model generated using-declarations. For example,
the final blocked sites include `DenseMapInfo.h@7863..7887`
(`llvm::detail::combineHashValue`), `DenseSet.h@6559..6580`
(`llvm::detail::DenseSetEmpty`) and `Hashing.h@15637..15655`
(`llvm::hashing::detail::get_execution_seed`). The label alone
does not identify the underlying Kiln refusal at each site.

The shared judge consumed four passes. At each forwarder-failure pass,
[`Basis::run`](../../crates/slip_cli/src/migrate_run/judge.rs) records
its site answers, then returns before applying directive repairs,
keeping ordinary confirmations for the winning pass or publishing an
image. For example, Slice R11 records 648 post-confirmed spelling sites
inside the pass while the round has zero published post confirmations.
SupportTests R9–R11 record 851, 851 and 853 inside the passes, with zero
published at round level.

Pair reinstatement grows fallback. The migration loop's
[`next_step`](../../crates/slip_cli/src/migrate_run.rs) takes no
ordinary pins on a round that grows fallback. Once the budget is gone,
the judge can run the special forwarder-only pass only if the ordinary edit
set already accepts. It never reaches that state here. With no other
progress, rounds 12 and 13 reinstate every pending pair and label them
`post_image` without an attempt. Even with zero forwarders at R14,
Slice carries 628 `admit_image_lookup_failed` and 2 `anchor_unnamed`
refusals. SupportTests carries 871 and 16. Slice also retains a
`spell_rejected` refusal without a pin holder at
`FileOutputBuffer.cpp@3095..3102`.

## Why Step 0 overshot

The [Step 0 replay](https://github.com/christopherfretz/slip/tree/cefaf503c)
cuts 4,310 Slice and 4,906 SupportTests kind-35 rows from the recorded
facts if any eligible ordinary route exists. It keeps the converged
control's 213 and 823 pins and runs one counterfactual fold. It then counts
anchors on the result. Even its 38 Slice and 125 SupportTests
unanchorable B1 requests leave their cuts in effect. Its lead anchor
chooses a containing run without requiring uniqueness or unanimous reader
coverage. Its cross-file trail check has reader-set containment without
actual declaration-before-use or include-order evidence.

That answers how far the graph can move with optimistic cuts. It never
proves that a using-declaration can be inserted at those anchors, that
each expected reader sees the intended qualified lookup and shadow set,
or that the recorded use survives with a certifiable route. It also
bypasses the real loop, where reinstating one tie can enlarge the held
component and invalidate other anchors. A realistic estimate needs to
measure only forwarders whose placement and lookup can actually be
established, feed failed pairs back into the fold, then judge the
resulting image. The 2,784/3,889 SupportTests B2 result additionally
cuts kind-7 S4 rows, outside the scope of the kind-35 implementation.

This branch records evidence for the design revisit. Draft #262 remains
unsubmitted at its existing head.
