# Full-destination stand-in, run 3

UNLANDED PROOF BRANCH, PARTS UNREVIEWED
Slip ef30820c010c628a406b3b08d430cc90fa709721, Kiln 4b3c3cae9c1e3a91525dad8657591469e6f1cb53
aarch64, g++ 13.3.0, gnu++17, clang level 22, libstdc++ 13, closed world, judged engine, destination full
Proof head 735c2fd66b14 plus WP-875, WP-876 and WP-877, digest scheme 26.

## Result

**237 of 861 owned entities moved (27.5%), up from 57 in run 2.**
The engine published a [95-file patch](final.patch) with
`stop_reason = refusal_free` after 26 judgments on 13 plans. The
independent build and test check found **zero wrong results**. The
main remaining limit was the input hold at judgment 16. It kept 555
entities in place, including 313 reached only by “expected a type”.

The original patch is 491,910 bytes, SHA-256
`21642864cb5952acda6b10c196e6a76a6da7bf9f12808d26db60f0cf2ec22761`.
The downloadable patch (491,195 bytes, SHA-256
`7c0cb46c10ca59011aaaf03b7efcdee3d9ac304be9ecab983be0eedbf2d70ba6`) splits hunks around six unchanged lines
whose operating-system name matches the publication filter. I trimmed
context on both sides of the splits to balance the hunks. The edits
are identical. I applied it without fuzz or offsets to fresh originals
and compared all 95 resulting files byte for byte with the tested copy.
See the [summary extract](result.json), [judgments](judgments.json)
and [selected log lines](migrate.log). The log's two judgments count
only the final control cycle. Each plan had two judgments.

| Run | Proposed owned movers, in plan order |
|---|---|
| [2](../run-2/REPORT.md) | 861, 857, 819, 817, 816, 815, 814, 775, 774, 57 |
| 3 | 861, 858, 820, 818, 817, 816, 815, 809, 254, 253, 249, 248, 237 |

For each plan I subtracted the stay keys from the union of the final
movers and the owned stayer census. Starting with plan 9 the explanation
files also contain 58 keys outside this union (50 primary-to-dependent
and eight unnamed positional). Counting lines would overstate the
owned input hold by 58.

| Cause of staying | Run 2 | Run 3 |
|---|---:|---:|
| Inputs | 717 | 555 |
| File | 33 | 14 |
| S7 | 34 | 31 |
| Reach | 7 | 7 |
| Finding | 5 | 3 |
| Diagnostic | 3 | 9 |
| Physical friend | 2 | 2 |
| Emitted | 1 | 1 |
| Ownership merge | 1 | 1 |
| Unnamed view | 1 | 1 |
| **Total** | **804** | **624** |

## The 51 readers from run 2

I matched the observer IDs of all 51 readers with a `Changed` finding
at judgment 20 of run 2. The [reader comparison](comparison.tsv)
shows both the same judgment number and the step with the same role.

* **At judgment 20, all 51 were accepted.** By then the wide input
  hold had already happened. Records with equal undecided rows
  sufficed for 50. For `RISCV.cpp`, GCC equality released four differing
  derived undecided rows. No reader in this group still had a sets-only
  difference. The four held readers outside the group all failed
  at `OSTargets.h:46` on `getDarwinDefines`.
* **At judgment 16, before the wide hold, GCC equality released 50
  of the 51.** Each had sets-only differences. This exceeds the earlier
  estimate of 48. The comparison could also release differing derived
  undecided rows. `DiagnosticTest.cpp` remained held. Among all 104
  readers the controller accepted 76 and held 28.

### Released rows

These are differing rows summed over readers, with each assertion pair
counted once. Equal undecided findings are excluded. The place columns
use the two images' holders and the union of matching units across the
judgment, following `CompiledHere::judge`. “No record” is
`not_known_compiled`, where compilation information is incomplete.
“No reader” is `compiled_by_no_reader`. The separate
`compiled_by_another_reader` and `place_not_known` counts were zero
throughout this table.

| Readers | Sets-only changed | Assertion pairs | Derived changed | Undecided | Compiled here | Class | No record | No reader |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| J2 all released | 4,986 | 66 | 0 | 54 | 17 | 108 | 1,544 | 3,437 |
| J16 all released | 3,727 | 71 | 0 | 86 | 35 | 118 | 1,174 | 2,557 |
| J16 released from the 51 | 3,422 | 59 | 0 | 49 | 22 | 94 | 1,026 | 2,388 |
| J20 all released | 3 | 0 | 0 | 12 | 10 | 0 | 2 | 3 |
| J20 released from the 51 | 0 | 0 | 0 | 4 | 2 | 0 | 2 | 0 |
| J26 all released | 0 | 0 | 0 | 4 | 2 | 0 | 2 | 0 |

All differing undecided rows here were `derived_indeterminate`. At J16
the 50 released readers from the 51 account for 3,530 rows. Of their
3,422 changed rows, 2,387 were compiled by no reader, 1,002 had no
record of compilation and 33 were at a class. Of the assertion pairs,
58 were at a class and one was compiled by no reader. Of the 49
undecided rows, 22 were compiled here, 24 lacked a record and three
were at a class.

### The reader still held at the wide step

The controller records a finding for `DiagnosticTest.cpp`. The run
summary retains the **first** string refusal in
`DiagnosticTest_diagnosticError_Test`, where `SourceLocation()` gained
`::llvm::` at J2. By J16 that argument had returned to its original
spelling. The remaining changed string in the accepted unit was
`diag::err_cannot_open_file` becoming `::llvm::diag::err_cannot_open_file`
at line 125. I checked the J16 overlay, the exact pair of text digests
in the verify shard and the strings in GCC assembly for that overlay.
The controller retained 183 owned keys. Every one was also covered
by another group.

[All 158 raw findings](held-keys.tsv) give the key, kind, location and
counter. They account for 156 differing rows. The counters below are
for this one reader, with the `verify.relaxed.` prefix omitted.

* 152 `changed` rows counted as `sets_only`, with 148 `gained` and four
  `lost`. For example, `b22100d058` at `DenseMap.h:392` in
  `isPointerIntoBucketsArray` had a first lookup count that grew from one to six. I replayed
  the four losses with `slip units --fields --diff` at this verify round.
  The first differing lookup count fell from two to zero for both
  `DiagnosticBuilder` overloads (including `3f359f9b11` at
  `Diagnostic.h:1359`) and from 27 to zero for both `PartialDiagnostic`
  overloads. For each of these keys, the rest of the strict fields
  matched after removing the lost list entries. This exhausts all
  four losses and leaves the other 148 keys as gains.
* Two `removed` and two `added` findings counted as two `assertion_pairs`
  at `PointerIntPair.h:169` and 172. At line 169 the removed key starts
  `58fb894bf7`, the added key `1c626fd13c`.
* Two `derived_indeterminate` findings fall outside those counters.
  `de629afde8` is a deduction at `gtest-printers.h:233` and
  `16e4aea674` a match at `raw-ostream.h:66`.
* `refused.no_unit`, `refused.digest`, `refused.keep`, `refused.site`
  and `digest.relax.sites.stmt_not_admitted` were all zero.

## What the comparison accepted

The `accepted` column in the judgment file counts positive verification
shards before comparison. To check the negative shards without a
ladder refutation, I joined their IDs to the control trace's unpublished
readers at that verify round and checked the GCC invocation log.
For these readers, only a covering equal answer from the command's
compiler clears the differing rows. A cached answer can do this without
a fresh compiler call. The [reader list](compared.tsv) separates the two.

| Judgment | Negative without refutation | Equal and released | Held | No comparison | Fresh assembly | Reused answer |
|---|---:|---:|---:|---:|---:|---:|
| 2 | 39 | 39 | 0 | 0 | 35 | 4 |
| 16 | 57 | 57 | 0 | 0 | 13 | 44 |
| 20 | 4 | 4 | 0 | 0 | 0 | 4 |
| 26 | 1 | 1 | 0 | 0 | 1 | 0 |

There were no hold reasons in these groups. Two **positive** shards
at both J2 and J16 were separately held for changed string constants,
`CharInfoTest.cpp` and `DarwinSDKInfoTest.cpp`. Thus J2's 21 positive
shards and 39 releases yielded **58 accepted and 46 held** after
control. At J16, 21 positive and 57 released yielded **76 and 28**.

## The wide step and the three locations

**All three locations returned.** At J14 the file step held three
entities in `ModuleMap.cpp` and `DiagnosticIDs.cpp`. Three more stayed
through related rules. The same 28 readers still failed at J16.
This time the controller held the movers in all their inputs, taking
plan 8's 809 proposed owned movers down to **254 on plan 9**.

| J16 leading reason | Example reader and first evidence | Readers | Distinct owned movers | Exclusive to reason |
|---|---|---:|---:|---:|
| Expected a type | `OpenMPKinds.cpp`, `IdentifierTable.h:121`, `LLVM_PREFERRED_TYPE(tok::TokenKind)` | 24 | 541 | 313 |
| No type named Severity in clang::diag | `DiagnosticIDs.cpp:116`, `LLVM_PREFERRED_TYPE(diag::Severity)` | 1 | 211 | 12 |
| Changed finding | `DiagnosticTest.cpp`, `DenseMap.h:392`, key `b22100d058` | 1 | 183 | 0 |
| String constant changed | `CharInfoTest.cpp`, `isDigit('0')` gained the `::llvm::` prefix | 2 | 53 | 2 |
| **Union** | | **28** | **555** | |

I joined each reader's survey inputs to the member keys, intersected
them with the proposed owned movers and checked each held count and
the complete union against the control trace. Shared inputs explain
the overlap. The other changed string was `VersionTuple(1)` in
`DarwinSDKInfoTest.cpp`, also gaining `::llvm::`. At J16 these two
readers covered 51 and 27 keys respectively.

At J17 and J18 on plan 9 there were **zero sets-only rows**. Positive
shards rose to 73 and 96. At J18 the only release was `RISCV.cpp`.
Seven readers still failed at `OSTargets.h:132` on `TargetInfo`.
After holds for Darwin targets and `AllocateTarget`, **seven readers
again failed at `OSTargets.h:123`** in J23 and J24 with “no template
named 'OSTargetInfo'” at
`return OSTargetInfo<Target>::getExnObjectAlignment();`. This time
a file step sufficed. Four main files contributed 11 movers in all,
four from `OSTargets.cpp`, three each from `Targets.cpp` and `X86.cpp`
and one from `M68k.cpp`. There was no second input step.

### Why two pairs of plans have the same counts

I compared each reader's verify outcome, ladder reason group, differing
row counts by kind and sets-only count. All 104 entries match between
judgments 9 and 11, 10 and 12, 13 and 15, and 14 and 16. The overlays
are different in each pair.

* Plan 5 proposed 817 movers after holding `OpenCLVersionID`. Plan 6
  also held `encodeOpenCLVersion`, leaving 816. The same 34 readers
  still failed on the unknown `OpenCLVersionID`. Their first error
  moved from the return type at `OpenCLOptions.h:40` to the declaration
  of `Code` at line 62. Holding `isOpenCLVersionContainedInMask` next
  removed this group of errors.
* Plan 7 proposed 815. Plan 8 held six more entities, leaving 809.
  They were `CustomDiagInfo`, `MMToken`, `ModuleMap`, `ModuleMapParser`
  and the two comparisons of `ModuleMap::KnownHeader`. The same 24
  readers still failed at `IdentifierTable.h:121`. The first message
  at `DiagnosticIDs.cpp:116` changed from “expected a type” to “no type
  named 'Severity' in namespace 'clang::diag'”. That reader still failed
  at the same macro. The finding reader also remained.

## Last judgment and independent check

Across [all 104 final shards](readers.tsv), **five** were decided by
records alone (an upper bound), **98** accepted with equal undecided
rows, **one** accepted only by comparison and **zero** held. There
are no final hold reasons to rank. The 98 readers contained 138,400
equal undecided findings. The remaining reader, `RISCV.cpp`, also
had 1,186 equal undecided findings and required equality for the four
differing derived undecided rows. None of those four was sets-only.

The run summary uses a narrower count of undecided readers. Of 53
readers with no changed input, 51 had equal undecided rows. Excluding
those 51 from the undecided group gives **56 / 47 / 1 / 0** in the
same order. All three earlier string refusals ended unchanged.
GCC compared 51 final readers and reported equal code for all 51,
including the only reader with released differences. It paired 13
symbols by order. The other 53 readers did not need a comparison.

I applied the patch without fuzz to a fresh copy of the stand-in
source and build trees. I used the [same independent rebuild procedure
as run 1](../run-1/REPORT.md#build-and-tests). g++ 13 rebuilt all
104 objects, then the three archives and `BasicTests` linked. The
test list was identical. [All 84 outcomes](proof.txt) matched by name,
with 81 passes, three skips and no failures. There was no accepted
reader that failed to compile, no new test failure and no release
with unequal code. This checks the stand-in's BasicTests closure.
The log also records 16 skipped read-only includes read by no
observer, a limit of this observation.

## Cost

The migration took **5,090.37 seconds wall** and **19,604.78 CPU
seconds** (18,957.33 user and 647.45 system). The second judge took
122.332 seconds, **2.40% of wall time**, and 361.09 compiler CPU
seconds. These figures exclude the independent rebuild.

| Peak | Measurement |
|---|---:|
| Coordinator | 2,987 MiB |
| Largest worker | 1,282 MiB |
| All workers together | 3,057 MiB |
| Largest compiler process | 657 MiB |
| All compiler processes together | 1,507 MiB |
| Shared pool | 12.59 GiB |

I used the worker job records, sampled individual high-water marks
and simultaneous RSS for process groups, and minute samples for
shared pool use excluding inactive file pages. No OOM kill or guard
stop occurred. No Slip or compiler process, excess slot or lost slot
remained after exit.

## What changed

The first merge (`0aad440d34de`) takes WP-876 at `85a5183de405`,
including WP-875 at `977064706483`, onto `735c2fd66b14`. The second
(`ef30820c010c`) takes WP-877 at `24941642ed73`. The combined digest
scheme is 26. The relaxed stream uses byte 3 for the class member list
and 4 for a dependent range-for. The five scheme goldens were generated
by the model tests.

Lint passed. All 564 model, 2,031 digest and 501 verify tests passed.
The filtered `migrate_run` tests passed 40 of 41 and `verify_job` passed
291 of 293. These three failures were left unchanged.

* `could_find_rows::another_match_in_compiled_code_is_refused_by_the_code`
  got the required refusal in the size case. The diagnostic on aarch64
  names `.word 3` becoming `.word 4`. The test expects `.long`.
* `s9_1_no_rules_shard_unchanged` and
  `wp187_step4_parse_options_and_production_invariance` each found one
  extra counter, `verify.relaxed.refused.no_unit = 1`.

## Commands and inputs

I built the merged head in a separate checkout with its pinned Kiln and
ran the [same commands](../REPORT.md#commands) as run 2, with
`--judge-rounds 40`. The stand-in tree, compile database, policy,
ownership list, GCC wrapper and memory guard are unchanged. The store
was empty. No baseline digest, image or precompiled header from an
earlier store was used. I used `--judged-control --closed-world`,
`SLIP_MUT_ADL=none`, `SLIP_TRIAL_REACH_HOLDS=1` and four workers.
The second judge was on throughout. No extra flag was needed.
The first preflight found too little free pool memory and exited
before starting Slip. I released cached pages of completed local
builds. The same guard then admitted the single migration.
