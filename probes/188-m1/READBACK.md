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
