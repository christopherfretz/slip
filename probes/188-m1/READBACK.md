# First slice judge pass

The F1–F4 image at `7e7da1817` moved 1,486 of 2,842 entities (52.3%).
Five translation units failed Clang, two failed verify, 133 were
indeterminate, and eleven were unchanged. No unit was counted as wrong.

## Refuted sites

With the native overlay, exact path mapping and physical diagnostic
coordinates, each of the five Clang failures lands on one distinct F2
declarator that was kept as written. The five pre-image ranges are in
`slice-f2-refuted.tsv`. The diagnostics are in Program.cpp and Signals.cpp
(`sys`), FormatVariadic.cpp (`support`), CommandLine.cpp (`cl`), and
YAMLParser.cpp (`yaml`). The original attribution published with no matched
sites lacked the geometry needed to make those associations.

The two verify rejections have three determinate findings outside the forced
ranges. JSON.cpp lost a derived `std::__detail::__or_fn` deduction in
libstdc++ `type_traits:175`. SpecialCaseList.cpp gained two derived
deductions around the bitmask `operator|` for `mason::sys::fs::perms`
(`BitmaskEnum.h:102,151`). These are one-sided substitution findings, the
same broad grading class studied in WP-424. We have no discarded-candidate
proof for these exact findings and assign none to a forced range.

## Run-wide verification

Five failed post parses made `closed_world_effective` false. Separately,
535 of 5,622 declared spelling obligations were unseen. Either condition
independently prevents the harness from counting locally clean units as
verified. The 133 indeterminate results comprise 120 all-indeterminate
mismatches and 13 edited units with locally clean verify results.

Each unseen spelling has exactly one selected reader. Its pre-image map
succeeded and its post-image parse was diagnosed. The spellings are in the
five failed source files (472), two included Unix implementation files (60),
and AllocatorList.h (3, with YAMLParser.cpp the sole reader). Of these, 121
overlap an F1 range and 414 overlap no audited forced range. They have
pre-image readers and should be rechecked when those observers parse again.
Any still-unseen forced spelling after that recheck lacks a surviving
witness for the D-1 pass. The control's 133 reliable units imply its
run-wide obligations gate cleared.

## Remaining ordinary-lookup stays

Round 1 has zero direct ordinary-lookup seeds. All 570 final S6
ordinary-lookup rows propagate through recorded kind-35 edges. Tracing the
parent edges ties 480 of them to two initial `macro_body` pins,
`BitmaskEnumDetail::operator~` (287) and `BitmaskEnumDetail::any` (193).
F5 bypasses both refusals. Its first run reached a 2,828-mover plan (99.5%).
The old harness aborted on a Clang rejection with a recorded site refusal,
so that run establishes a plan census only. The fixed harness is needed
for the F5 and B2 judge results.

## Judged reruns at `18a1f640a`

| Target and switches | Planned movers | Clang rejected | Verify rejected | Indeterminate | Reliable edited units | Wrong |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| lib-support-slice, F1–F4, five F2 ranges unforced | 1,481/2,842 (52.1%) | 4 | 2 | 134 | 0 | 0 |
| lib-support-slice, F1–F5 | 2,828/2,842 (99.5%) | 121 | 0 | 19 | 0 | 0 |
| tp.dependency-stays, F1–F4 | 203/229 (88.6%) | 3 | 1 | 14 | 0 | 0 |

### F5 slice

The 121 Clang rejections trace to four distinct forced ranges (107 units)
and one directive-emission defect with no matching forced range (14 units).
All ranges below are half-open pre-image byte offsets.

| Range | Accepted force | Rejected units | Evidence |
| --- | --- | ---: | --- |
| `include/llvm/ADT/Hashing.h:14364..14382` | F4 `divergent` | 103 | Clang points into the unedited `::llvm::hash_value` at line 366. |
| `include/llvm/ADT/BitmaskEnum.h:7170..7208` | F5 `macro_body` | 2 | Both caret locations map back to the same macro invocation at line 189. |
| `lib/Support/Atomic.cpp:572..577` | F5 `directive_visibility_unknown` | 1 | The forced range is the `using` token. The caret is at `llvm` in the same directive. |
| `lib/Support/DeltaAlgorithm.cpp:460..465` | F5 `directive_visibility_unknown` | 1 | The forced range is the `using` token. The caret is at `llvm` in the same directive. |

For the remaining 14, the exact post-image contains
`using namespace llvm; using namespace ::mason;`, and Clang rejects
`llvm` as an undeclared namespace. Removing the old leg alone lets Clang
compile both KnownBits.cpp and DivisionByConstantInfo.cpp with the exact
post-image VFS and original compile arguments. This is the WP-190 placement
defect. The F5 image met the maximum of 30 refuted forced sites and recorded
zero wrong, and exceeded the maximum of five units without a forced site to
blame. The coordinator's GO, slower call treats the WP-190 class as a caveat.

The first attribution combined three path conventions without a shared
mapping. Unit diagnostics used repository-relative names, summary and round
rows used `$CORPUS`, and the native overlay used hub-absolute names. It
also lacked exact pre-image bytes. Normalizing all three and loading the
native overlay resolves 105 direct matches. The two same-directive
associations above were checked against the post blobs. The caret and
forced keyword occupy distinct byte ranges.

[F5 hub artifacts](https://github.com/christopherfretz/slip/tree/2faa8919bda19c63e492dbdffa8dd0979d9dbf51/evidence/m188g)

### B2

All three Clang rejections map directly to two distinct forced ranges.

- F4 `rebuilt`, `build/include/llvm/TargetParser/AArch64TargetParserDef.inc:24191..24203`.
  Clang finds `VersionTuple` undeclared at line 460 in both
  AArch64TargetParser.cpp and TargetParserTest.cpp. The generated include
  itself is unchanged.
- F2 `declarator_placement_unknown`,
  `lib/TargetParser/TargetParser.cpp:11308..11339`. Clang finds `AMDGPU`
  ambiguous at line 214 in the retained `fillValidArchListAMDGCN` declarator.

The single verify rejection in RISCVISAInfoTest.cpp is outside the forced
ranges. It is the known WP-424 one-sided derived deduction at
`raw_ostream.h:426` for the forwarding `operator<<` with
`std::basic_ostream<char>&` and `llvm::RISCVISAInfo`. The exact judge
report has one pre-only derived change for that observer. B2 meets the
refuted-site and unattached-unit ceilings and records zero wrong.
The failed post parses still close the existing run-wide acceptance gate.

[B2 hub artifacts](https://github.com/christopherfretz/slip/tree/d5ff3a7b2ef380adec0ff2ffcf08d5a5ba9d50d1/evidence/m188c)

### Five-site unforce replay

None of the five excluded physical ranges intersects an accepted forced
range in any round. FormatVariadic.cpp leaves the Clang-rejected set. The
other four fail on subsequent declarators with the same ambiguous-nominee
shape. CommandLine.cpp now reports line 1025, Program.cpp line 57,
Unix/Signals.inc line 340, and YAMLParser.cpp line 692. The rejected
JSON.cpp and SpecialCaseList.cpp remain. The accepted phase has 865 forced
ranges (831 F1, 30 F2, four F3). Effective closed world is still false,
and 546 of 5,638 spelling obligations are unseen. All those obligations
are in the four failed source files, their Unix includes, or their
sole-reader AllocatorList.h header. Banning the five first ranges reduced
the mover count by five and exposed further failures before the run-wide
gate could clear. D-1 needs a per-site progression and per-unit acceptance.

[Rung-2 hub artifacts](https://github.com/christopherfretz/slip/tree/b3a8df68c6be62e967c3e0836d5e1e2cc19f622d/evidence/m188r)

### Attribution replay

From each unpacked judged artifact checkout, dump the native overlay
with `slip dump verify-store/overlays/*.ovly > overlay.json`. Decompress the
summary, verify report and corpus result JSON. With the matching LLVM and
generated corpus under `$LOCAL_CORPUS`, run:

```sh
python3 probes/188-m1/attribute.py "$RUN" \
  --result "$RESULT_JSON" --overlay-dump overlay.json \
  --path-map "/build/slip-helper/corpus=$LOCAL_CORPUS" \
  --path-map "\$CORPUS=$LOCAL_CORPUS" \
  --path-map "llvm=$LOCAL_CORPUS/llvm/src/llvm" \
  --path-map "build=$LOCAL_CORPUS/llvm/build" \
  --clang-text-is-physical --pre-from-source
```
