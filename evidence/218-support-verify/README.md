# WP-450 SupportTests verdict delta

The head is Slip `1e4407069` on Kiln `bc441d23d` from
`probes/218-support-store d93796918`. It moves 1722/3889 owned keys
(44.3%), with zero wrong and zero Clang rejections. The comparison
store is Slip `51c5046f3` on Kiln `6c57c29bc` from
`probes/206c-support-store 763d10a6b`, with 1592 movers. The comparison
is across pins and includes staged WP-442 in the control. The
same-pin main run is pending.

All 297 observer IDs agree. The rule for the outcomes in
`unit-transitions.tsv` combines the final Map refusal with the
Verify report, and reproduces both published totals. Of the 34 units
that shed their final `spell_rejected` refusal, 33 expose indeterminate
Verify rows and one exposes a determinate rejection. Two other units
retain `spell_rejected` and lose acceptance by outcome.

## Previously indeterminate substitutions

The 33 units have 12,841 `derived_indeterminate` rows and exactly
matching per-unit counts on the two images. Of those, 12,839 match
by kind, key, file and pre-/post-image digest. The two exceptions
are in `InstructionCostTest.cpp`. Their keys and pre-image digests
match and their post-image digests differ. Where the report gives
a cause, it is `unaccounted substitution/unaccounted`.
`EndianTest.cpp` is the only changed-verdict unit with a recorded
string relaxation. It has 12 markers on each image. WP-430 is
already in the measured head. Across the full reports it accepts
145 keys with 587 markers in the control and 148 with 594 in the
head.

## Candidate evidence

- `TimerTest.cpp` gains two `derived_changed` rows over 362
  indeterminate rows. The head places `TimeRecord` in `mason` and
  the generic `operator<<` at `raw_ostream.h:426` stays in `llvm`.
  The rejected deduction with arguments `std::basic_ostream<char>&`
  and `TimeRecord` loses its ADL route. The associated
  `StreamSwitch` match at the GoogleTest custom `raw-ostream.h:66`
  changes its digest. The original `ItaniumDemangle.cpp` rejection
  remains.
- `VirtualFileSystem.cpp` and `YAMLTraits.cpp` gain three and five
  `derived_changed` rows. Each names a failed deduction for the
  `dyn_cast(std::unique_ptr<From>&)` overload in `Casting.h:667`.
  That overload moves to `mason`. Both files still call the
  `llvm::dyn_cast(From*)` overload. The new candidate rows keep
  these observers out of the outcome tier even though final Map
  already records `spell_rejected` for both.
- The per-shard `verify.relaxed.attempts_unproven` counts are
  2, 3 and 5, respectively. The default proof also accepts other
  attempts in the last two observers (4 and 2). The cause of each
  proof failure inside WP-345/WP-391 remains to be reduced.

Clang 19 compiles all three observers in both complete patch images
using the same local LLVM compile commands. For TimerTest, the
control includes the original command's source via a generated
wrapper and asserts that
`decltype(llvm_gtest::printable(std::declval<const llvm::TimeRecord &>()))`
is `const llvm::TimeRecord &`. The head repeats this with
`mason::TimeRecord` and returns its same-type reference as well.
For the two casting observers, Clang's `-ast-dump-filter=dyn_cast`
shows used specializations of the same `llvm` pointer overloads
on both images. The input and output type namespaces follow the
entities that move, including the YAML scalar and block-scalar
nodes. These probes confirm selection at the affected operations
and do not replace the Verify proof.
