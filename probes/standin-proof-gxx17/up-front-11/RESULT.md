readers whose `order.sequence` is not equal: 0. One reader lacked a source map and was already unknown.

front end head with an unreviewed order guard and an unapproved visibility round; one variable-definition false equal open: no equal of this run is a proof. This label applies to every figure below. Both heads are UNLANDED and unreviewed.

# Stand-in digest run 6

Tool result — digest: 98 equal / 5 equal in core / 0 different / 1 unknown of 104; compiled: 103 equal, 1 different; false equal: 0; proposed 857 of 861; accepted 103 of 104

`decided_by_digest` 98, exit 1, wall 1746.67 s, sampled pool peak 9.77 GiB.
Slip `5265c1909b38cb26c37dcaa736563b694e905f4f`, Kiln `6bc6b88a0ae98f55c8a40da5e6988f264cd3357e`.

## Counts with the sequence restriction (reported figure)

| Digest | Compiled equal | Compiled different | Total |
|---|---:|---:|---:|
| equal | 98 | 0 | 98 |
| equal in core | 4 | 1 | 5 |
| different | 0 | 0 | 0 |
| unknown | 1 | 0 | 1 |
| total | 103 | 1 | 104 |

| Records | Equal | Equal in core | Different | Unknown |
|---|---:|---:|---:|---:|
| accepted | 5 | 0 | 0 | 0 |
| undecided | 93 | 5 | 0 | 1 |
| refused | 0 | 0 | 0 | 0 |

| Run 5 → run 6 | Equal | Equal in core | Different | Unknown |
|---|---:|---:|---:|
| equal | 93 | 0 | 0 | 0 |
| equal in core | 0 | 5 | 0 | 0 |
| different | 2 | 0 | 0 | 0 |
| unknown | 3 | 0 | 0 | 1 |

## Counts as the tool answered

| Digest | Compiled equal | Compiled different | Total |
|---|---:|---:|---:|
| equal | 98 | 0 | 98 |
| equal in core | 4 | 1 | 5 |
| different | 0 | 0 | 0 |
| unknown | 1 | 0 | 1 |
| total | 103 | 1 | 104 |

| Records | Equal | Equal in core | Different | Unknown |
|---|---:|---:|---:|---:|
| accepted | 5 | 0 | 0 | 0 |
| undecided | 93 | 5 | 0 | 1 |
| refused | 0 | 0 | 0 | 0 |

## Declaration sequence check

The [order table](order-states.tsv) lists the tool and adjusted verdicts of all 104 readers. Kiln can treat a changed sequence as equal on the strength of matching effects alone. The reported figure counts every sequence without equality as unknown. This adjustment leaves each compiled result unchanged.

The stored verdict omits a sequence change when effects match. After the migration I replayed the original observers with the stored plan, declared changes and judged overlay, using Slip’s parse options and `with_judged_move` on the source and Kiln identity on the image. I checked the replay verdict and both the live and non-equal live row counts against all 103 comparable shards. All matched. No new migration or change to a plan was involved.

The 103 comparable readers all had equal sequences. The move was refused for `SourceManager.cpp`, so it had no source comparison and was already unknown.

No reader depended solely on the effects model for an equal order verdict. The raw effects agreed in 8 comparisons. In the other 95 both sides reported `NotCovered(order of declarations changed)` for effects. The equal sequences settled all 103. None showed a change in end-of-unit instantiation order in the sequence comparison.

## Comparison baseline

[Run 5](../up-front-10/RESULT.md) used Slip
`93e0c2ba9e395fcba411c52253bc02756ecfafe2` with Kiln
`f07b98767750dc0d017275568c63bf9f786e646e`. The comparison below joins
readers by unique main filename and uses the second judgment of the
one plan in each run.

## Run conditions

Both runs moved Clang Basic into full LLVM. They used the same 104
GNU++23 commands, 318 owned files and four declared stays on aarch64,
level 22, closed world, `-DNDEBUG`, g++ 13.3.0 and libstdc++ 13.
Each used a fresh store, two workers, a 9 GiB scheduling budget,
a 16 GiB shared pool, plain mode, and
`--outcome-digest first --cross-check-compiled`.
`SLIP_MEASURE_UNKEYABLE=1` was set and `SLIP_TRIAL_REACH_HOLDS` was unset.
The input hashes and timestamps matched before and after.

## Slip changes

The gitlink at `kiln` moved to the pin above. All other changes are in
`crates/slip_refactor/src/relocate/requalify/outcome.rs`. Line numbers
refer to the run 6 commit.

| Lines | Change |
|---|---|
| 94–99 | A whole-unit error still returns immediately. Keep the other unknowns for state and row reporting. |
| 151–159 | Describe each compared state with its part name, side and Kiln reason, or mark unequal digests as different. |
| 160–174 | Record unit items first. Kiln’s sequence guard can settle order on its own. Report sequence and effects together when neither settles equality. |
| 179, 182, 184 | Name `init_order` in its diagnostics. |
| 188–191 | A consulted unknown state wins even if a difference coexists. Return the unknown reason alone in that case because the shard cannot store different rows under an unknown verdict. |

Kiln's `compare` supplies the verdict. Slip hashes nothing here.
An equal `order.sequence` settles order without consulting
`order.effects`. When the sequences do not compare equal, Kiln
compares effects. A changed initialization order can be at best equal in core.


## Pair and reader controls

The [reduced pair](../up-front-10/RESULT.md#reduced-from-real-code)
and all three controls used `-std=gnu++23`. The standalone reader checks
used the original sources and the retained run 5 image, with their
respective database flags except for the compile and output arguments
and GCC's `-fno-lifetime-dse`. The driver uses the same main file path
on both sides, the move on the source and identity on the image.
Every live row, `unit`, `init_order` and `order.sequence` compared equal.
The effects column shows what the guard bypassed.

| Case | Live rows | Kiln verdict | Raw order.effects |
|---|---:|---|---|
| Pair, rejected candidate `f(B)` | 7 | Equal | different |
| Remove `f(B)` | 7 | Equal | equal |
| Remove the call `f(0)` | 6 | Equal | equal |
| Copy `B` directly | 5 | Equal | equal |
| `IdentifierTable.cpp` | 1,277 | Equal | source `NotCovered(order of declarations changed)` |
| `DependencyDirectivesScanner.cpp` | 1,029 | Equal | source `NotCovered(order of declarations changed)` |

I checked all 265 run 6 overlay paths byte for byte against the
retained image. All matched. The [edit audit](file-order.tsv)
found 259 files with only name or qualification edits, one file
with [six namespace splits](splits.tsv) and five unchanged files.
Of the [17 readers of `CharInfo.h`](reader-order.tsv), 16 were equal
and `CharInfoTest.cpp` was equal in core as measured by the tool.
No written declaration moved.

All 104 commands carry `-fvisibility-inlines-hidden`. None carries
`-fvisibility=hidden`, `-fvisibility=protected` or `-fvisibility-ms-compat`.

## Run 5 to run 6 as the tool answered

[All readers and both verdicts](readers.tsv) include the compiled
cross-check on the run 6 image. Each row below gives a run 5 class,
each column a run 6 class.

| Previous → current | Equal | Equal in core | Different | Unknown |
|---|---:|---:|---:|---:|
| equal | 93 | 0 | 0 | 0 |
| equal in core | 0 | 5 | 0 | 0 |
| different | 2 | 0 | 0 | 0 |
| unknown | 3 | 0 | 0 | 1 |

- equal in core → equal in core (5) — `CharInfoTest.cpp`, `DarwinSDKInfoTest.cpp`, `DiagnosticTest.cpp`, `SarifTest.cpp`, `SourceManagerTest.cpp`.
- different → equal (2) — `DependencyDirectivesScanner.cpp`, `IdentifierTable.cpp`.
- unknown → equal (3) — `FileManager.cpp`, `ParsedAttrInfo.cpp`, `Preprocessor.cpp`.
- unknown → unknown (1) — `SourceManager.cpp`.

### Recovery of run 5

All 93 previously equal readers retained full equality.

### Readers with another verdict

| Reader | Verdict | Reason or component | Compiled |
|---|---|---|---|
| `CharInfoTest.cpp` | equal in core | spelled_text (16) | equal |
| `DarwinSDKInfoTest.cpp` | equal in core | spelled_text (7) | equal |
| `DiagnosticTest.cpp` | equal in core | spelled_text (1) | equal |
| `SarifTest.cpp` | equal in core | spelled_text (1) | equal |
| `SourceManager.cpp` | unknown | source: the front end refuses the move of the plan: DestinationAmbiguous: `clang::operator==` and `llvm::operator==(const llvm::DenseMapIterator<clang::FileID, Entry> &, const llvm::DenseMapIterator<clang::FileID, Entry> &)` | equal |
| `SourceManagerTest.cpp` | equal in core | spelled_text (5) | different |

## Order, image parsing and move construction

An arriving candidate can cause a template to instantiate earlier, changing the end-of-unit sequence even when written definitions stay in place. The sequence check found no such difference here.

Neither prior constructor alarm recurred. No reader was different or unknown because of order in the tool verdicts.

All 104 judged images parsed without errors. Only `SourceManager.cpp` had a refused move.

| Construction refusal | Readers |
|---|---:|
| `Clash` | 0 |
| `DestinationAmbiguous` | 1 |
| `DifferentTargets` | 0 |
| `Redundant` | 0 |

The map filter dropped no entries.

### Why the SourceManager.cpp move was refused

This is a **name** check on `operator==`. Kiln had already found the
destination namespace `llvm`. I read the three declarations from
`DeclIdentityMoveError::DestinationAmbiguous` in the source parse.

- The incoming declaration is a **function template** in
  `clang/include/clang/Basic/CustomizableOptional.h:111:16`,
  written `template <typename T, typename U> constexpr bool operator==(const CustomizableOptional<T> &X, const CustomizableOptional<U> &Y)`.
- The existing declaration is a **function**, a hidden friend defined
  in `llvm/include/llvm/ADT/DenseMap.h:1292:15`,
  written `friend bool operator==(const DenseMapIterator &LHS, const DenseMapIterator &RHS)`.
  The specialization uses `clang::FileID` and the local `Entry` of
  `SourceManager::isInTheSameTranslationUnit`. The local class is at
  `clang/lib/Basic/SourceManager.cpp:2074` and the `SmallDenseMap`
  that uses it is at line 2078.
- The friend belongs **directly to llvm**. Its semantic parent is the
  destination scope, its declaration is in `lookup_local` and
  `shadow_using` is empty. Neither an inline namespace nor a using
  declaration or directive is needed. `check_destination_name` in
  `identity/movement.rs` includes local hidden friends even when
  qualified lookup omits them. `check_candidate` passes this same
  ambiguity error to the overload signature encoder when a signature
  cannot be encoded.

[Three-line reduction from real code](local-friend.cpp), GNU++23.
Select the `clang` namespace in `DeclIdentityMove::with_stays` for
`clang` → `llvm` with empty stays and retained specializations.
It returns `DestinationAmbiguous` with the same two kinds and direct
friend. Moving only `struct Entry {};` out of `g` to file scope makes
construction succeed and the comparison return Equal with three
live rows. Both the reduced source and its namespace-renamed image
pass `g++-13 -std=gnu++23 -fsyntax-only`.


## Unknowns

Counts include live rows in readers with a different overall verdict.
A reader can have rows with more than one reason. Unit-wide reasons have no row key or location.

| Reason | Rows | Readers | New | Example |
|---|---:|---:|---|---|
| DestinationAmbiguous: `clang::operator==` and `llvm::operator==(const llvm::DenseMapIterator<clang::FileID, Entry> &, const llvm::DenseMapIterator<clang::FileID, Entry> &)` | 0 | 1 | no | `SourceManager.cpp`, unit only, no row key or place |

No live row was unknown, different, added or removed.
There were zero `UndecidedQualifier` rows and zero
`RefersToUnkeyable` rows. The one unknown reader had no source map and therefore has no compared rows.


## Equal in core

These totals cover all listed live rows, including those in units with
another verdict. Initialization order is a unit property.

| Component | Rows | Readers | Example |
|---|---:|---:|---|
| `position` | 0 | 0 | — |
| `name_text` | 0 | 0 | — |
| `spelled_text` | 30 | 5 | — |
| `init_order` | — | 0 | — |

| Reader | Overall | Position | Name text | Spelled text | Initialization order |
|---|---|---:|---:|---:|---:|
| `CharInfoTest.cpp` | equal in core | 0 | 0 | 16 | 0 |
| `DarwinSDKInfoTest.cpp` | equal in core | 0 | 0 | 7 | 0 |
| `DiagnosticTest.cpp` | equal in core | 0 | 0 | 1 | 0 |
| `SarifTest.cpp` | equal in core | 0 | 0 | 1 | 0 |
| `SourceManagerTest.cpp` | equal in core | 0 | 0 | 5 | 0 |

### Compiled disagreement

As in run 5, `SourceManagerTest.cpp` was equal in core and failed the
compiled comparison. Its five `spelled_text` rows are other test bodies.
The first differing instruction in
`isBeforeInTranslationUnitWithMacroInInclude_Test::TestBody`
was `adrp x25, :got:_ZTVN4llvm19TrivialModuleLoaderE` on the source side
and used `x24` on the image side. The reader was refused. The false-equal
count covers full digest equality only.

## Decisions and items

The digest settled **98** readers. The compiler accepted **5** more, two with equal undecided rows and three with differing rows.
Of the 98 equal readers, five were already accepted by records. The other 93 were undecided by records. The cross-check compiled all 104 readers.
[Items](items.tsv) lists 0 conflicts and 239 gaps.
All 239 gaps belong to the one refused reader, `SourceManagerTest.cpp`.

`SourceManagerTest.cpp` — 3 Added, 229 Changed, 1 DerivedChanged, 3 DerivedIndeterminate, 3 Removed.

## Cost

Wall time 1,746.67 s. Peak sampled pool use
9.77 GiB of 16 GiB, measured once per minute as
current usage less inactive file pages. Exit 1.
The run ended after the two judgments of the first plan without publishing a migration.
No memory stop, panic or retry.

The table ranks the five slowest readers by their longest logged job
over all map and verify phases. The phase number is the stored round.
Verification includes digest work. The job logs do not separately time
the digest or include the external compiled comparison.

| Reader | Phase | Wall (s) | Peak RSS (MiB) |
|---|---|---:|---:|
| DiagnosticIDs.cpp | `verify.9223372036854775809` | 30.016 | 1045.7 |
| Targets.cpp | `verify.9223372036854775809` | 26.700 | 1441.3 |
| SourceManagerTest.cpp | `verify.9223372036854775809` | 22.473 | 1217.1 |
| PPMacroExpansion.cpp | `verify.9223372036854775809` | 20.342 | 1113.7 |
| PPDirectives.cpp | `verify.9223372036854775809` | 20.281 | 1140.2 |
