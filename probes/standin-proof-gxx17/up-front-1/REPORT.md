# Up-front migration of the full stand-in

UP-FRONT PASS TOOL (`proof/run7` `00b31e18e13c`, UNLANDED AND IN REWORK), stand-in = clang `Basic` into the FULL `llvm` namespace, g++ 13.3, libstdc++ 13, `-std=gnu++23`, aarch64, level 22, closed world, engine, `-DNDEBUG`, collisions held by hand.

## Pass 1

The [policy](pass1.policy) bound four owned entities. It kept
`clang::TargetOptions`, `clang::isASCII(char)`, `clang::isDigit(unsigned char)`
and `clang::isHexDigit(unsigned char)`. The latter two name targets covered
every observed overload, one each. The signature target left the other
three overloads of `isASCII` free to move. The initial stay ledger
contained exactly these four S3 entries and no automatic holds.

I used Slip `00b31e18e13c` with Kiln `10fb7ab215fa`, a release build,
the same 104 commands and compiler wrapper as run 6, a fresh store,
four workers and a 9 GiB engine budget. Placement assumptions and judged
control were enabled. The two judgments cover the initial image and the
trial of local spelling changes, including compiled comparison.
The two-judgment limit prevents a second plan. A separate guard watches
for a second basis. The counts below concern proposals in the first plan,
not a published patch.

**857 of 861 proposed. 101 of 104 readers accepted, five by records
alone and 96 by compiled comparison. Three readers remained refused
for two causes, both P.** No new collision, spelling gap or unclear
cause remains. There is no further name to add to the policy.

All 104 readers parsed and reached comparison. The records settled
three completely and accepted two more despite undecided rows.
The compiler settled 96 of the remaining 99. The run exited 0 at
`budget_exhausted` after 938.54 s (3,516.66 s user and 119.30 s system).
Pool use peaked at 10.73 GiB of 16 GiB in minute samples of memory.current
less inactive file cache. All 318 originals matched before and after.
Only one basis was written. No patch was published.

## The two causes

### P · The printer dependency changed while the selected printer stayed the same

The first ladder findings were both `Changed` in read-only LLVM headers.
The complete [findings](pass1-findings.tsv) include the additional rows
and the two sides' digests.

| Reader | First finding | Deciding substitution | Count |
|---|---|---|---:|
| FileEntryTest.cpp | DenseMap.h:1151:37, CXXThisExpr in `SmallDenseMap::shrink_and_clear` | FileEntryRef | 1 |
| FileManagerTest.cpp | ArrayRef.h:117:31, DeclRefExpr in `ArrayRef`'s initializer-list constructor | FileEntryRef and DirectoryEntryRef | 2 |

The counts are `verify.relaxed.found_differs` in the control judgment.
The successful `FindFirstPrinter` substitutions at gtest-printers.h:325
have keys beginning `507bc420` and `180b5e32`. For each occurrence
both complete digests match the corresponding source and image digests
in [the earlier field comparison](../run-6/j18-cause.md). The test
selects `StreamPrinter::PrintValue` at gtest-printers.h:233 on both
sides. The image adds a dependency on the existing forwarding operator
at raw_ostream.h:426. The failed `StreamSwitch` attempts are separate.
Equal compiled code could not clear the counter in `settle_undecided`.
This is a proof gap. There is no evidence of a different selected call.

### P · Register allocation in SourceManagerTest.cpp

The first finding was `Changed` at ArrayRef.h:117:31, the same DeclRefExpr
as in FileManagerTest.cpp. The refusal came from the assembly comparison
of `isBeforeInTranslationUnitWithMacroInInclude` (SourceManagerTest.cpp:575).
The first differing instruction loaded the same TrivialModuleLoader vtable
address with `adrp` into x25 on the source side and x24 on the image side.
Using this revision's symbol matching on the cached pair, all 49 differing
lines out of 1,210 in that body match under the x24/x25 and w24/w25 swap.
Five other bodies differed only in printed text (50 lines). The comparator
named no mover. This is compiler noise, with no evidence of a changed call.

A separate `DerivedChanged` row, `51978cb2`, records a new attempted
deduction of the forwarding operator at raw_ostream.h:426 for
`std::basic_ostream<char> &` and `llvm::SourceLocation`.
The enable_if excludes reference types and requires a raw_ostream
subclass. This candidate cannot win. DiagnosticTest.cpp had the same
row and was accepted. SourceManagerTest.cpp had zero `found_differs`.
Its three indeterminate rows concern HasAddHashT, PrintValue and
StreamSwitch. None supplied a further refusal.

### The hold the control would try

This is a projection from the first plan, with no refold or second plan.
The two judgments ended at the trial budget. All 475 ladder findings
were unattributed, with zero refuted sites or units, zero named emitted
movers and no separate gate issue. There was no narrower target.
In `sweep/control/stay.rs`, `Projection::stay` would reach `whole_files`
under normal budget. The survey membership of the refused main files
intersected with the 857 movers gives the following direct holds.

| Reader | Findings | Reason | Names |
|---|---:|---|---:|
| FileEntryTest.cpp | 108 | file, FileEntryTestHelper and six test classes | 7 |
| FileManagerTest.cpp | 128 | no moving main-file declaration | 0 |
| SourceManagerTest.cpp | 239 | file, SourceManagerTestHelper | 1 |

That gives eight direct file holds. The fallback to every input only
runs if all three main-file sets are empty. No automatic hold was applied.
The list counts independent reasons for refusal, grouping repeated
findings of the same kind. The table linked above gives every row.
