PARTIAL — 35 of 104 readers judged, all unknown. Of these, 34 report `NotCovered(place where a function is emitted)` and one reports `DestinationAmbiguous`. No final compiled cross-check or acceptance count is available.

# Fourth digest pass on the stand-in reduced from real code

Slip `98eb8fab15513bc5da64e38b0b302f140113e042` with Kiln
`f8af9c798238afdce0687b930bd875ef2166236a`. UNLANDED, unreviewed.
Only the Kiln pin changed in Slip. Clang Basic into full LLVM, aarch64,
GNU++23, g++ 13.3.0 and libstdc++ 13, level 22, closed world, `-DNDEBUG`.
Two workers, 9 GiB scheduling budget. The source, 104 database commands,
318 owned files and four policy stays matched the [previous pass](../up-front-7/RESULT.md).
This run used a fresh store, plain mode, `--outcome-digest first
--cross-check-compiled` and `SLIP_MEASURE_UNKEYABLE=1`.
`SLIP_TRIAL_REACH_HOLDS` was unset. No final plan summary was written.

## What changed

[Readers and exact reasons](readers.tsv) lists all 35 completed shards
of the second judgment. The first judgment is excluded. The 69 remaining
readers have no result here.

| Previous verdict | Now unknown due to emission order | Now unknown due to move construction |
|---|---:|---:|
| Equal | 25 | 0 |
| Equal in core | 2 | 0 |
| Unknown | 7 | 1 |
| Different | 0 | 0 |

`SourceManager.cpp` retains its source-side `DestinationAmbiguous` refusal
for `clang::operator==` and
`llvm::operator==(const llvm::DenseMapIterator<clang::FileID, Entry> &, const llvm::DenseMapIterator<clang::FileID, Entry> &)`.
The other 34 readers have a unit-wide reason with no source or image prefix.
Kiln's `outcome/order.rs:102` supplies the emission-place reason.
Slip's `crates/slip_refactor/src/relocate/requalify/outcome.rs:94`
returns immediately for a unit unknown with a reason. It does not
record the side or list the individual row comparisons.

All 35 shards have empty live row counts and no example key or place.
There is no `UndecidedQualifier` row to split. This gives no evidence
that previous unknown rows were resolved. Separately, the measurement
logs still identify the reference from `FileManager.cpp`, key
`9085c1946a5dde364ce4a7c61de79a15`, as
`RefersToUnkeyable(Unsupported)` on both sides. The referenced declaration
is the `CXXRecord` for `hash_state` at `llvm/ADT/Hashing.h:252:8`.

## Visibility in the input commands

The digest does not account for these options. [Per-command flags](visibility.tsv)
uses 1 for present and 0 for absent, counting each option at most once per command.

| Option | Commands of 104 |
|---|---:|
| `-fvisibility=hidden` | 0 |
| `-fvisibility=protected` | 0 |
| `-fvisibility-inlines-hidden` | 104 |
| `-fvisibility-ms-compat` | 0 |

The run was stopped deliberately with SIGTERM after 1,421.54 seconds
because the new emission-order check obscured the reader comparisons.
Sampled pool use peaked at 9.37 GiB of 16 GiB. Both workers exited,
all slots returned, and all 318 file hashes and timestamps matched the
pre-run snapshot.
