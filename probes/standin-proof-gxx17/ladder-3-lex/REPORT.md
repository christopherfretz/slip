tool: 59865355d8205ccd915785b157996ca5c20e3fea + unreviewed WP-1001 at 0ac79db5d477. Map 838.79 s, survey first 16 and all 356 unreached (7 at 181.33 s, versus 159.13 s first to last for 168 on rung 2). Rung 3 BasicTests+LexTests: units 356, owned files 914; proposed unavailable; readers accepted unavailable of 356; published n; builds, links, tests unrun (baseline 203 of 206 passed, 3 skipped); turns 2; list after turn 1 unavailable, conflicts and gaps by class unavailable; renames by Slip 4 (1 initial refusal); hand edits 1 (91 places inherited); tool defects sidestepped 4, 1 more blocked the list; edit gaps recorded 1; decided by records / digest / over the records unavailable; time to stop 1475.06 s; peak coordinating process 0.462 GiB, largest worker 1.107 GiB, total 4.303 GiB.

The migration stopped during the placement survey, before judgment.
Neither turn produced a conflict list or a patch. No decision counts
are available. [Test names and outcomes](tests.tsv) show the unmoved
baseline. A dash in the last column means there was no published image
to test.

There were four source workarounds for tool defects, two inherited
and two new. The inherited namespace edit also addressed a language
collision. The new workarounds reorder three definitions in one file
and qualify one call in another. The fifth defect, loss of the list
when a reader fails to map, has no independent workaround here. All
five remain open for purposes of this measurement. The survey cutoff
is a separate scaling result. No stay or waiver was declared.

## Scope and baseline

This measures Clang moving into the full LLVM namespace on LLVM 19.1.7,
aarch64. Slip main `59865355d8205ccd915785b157996ca5c20e3fea` used
Kiln `60cbf58e9be4cb9ad4a82b07219b06ce325ab222`.
The supplied commands use g++ 13.3, libstdc++ 13, `-std=gnu++23` and
`-DNDEBUG`.

I took the union of BasicTests and LexTests from CMake's dependency
graph, matching objects to the compilation database. I excluded the
host TableGen tools and kept LLVM dependencies read-only. I checked
the Clang units against the recorded archive and link commands.
Of 347 LexTests units, 95 are also in BasicTests. Adding the nine test
objects unique to BasicTests gives 356. Relative to BasicTests, the 252
extra units comprise 108 AST, 77 Sema, 30 Analysis, 17 Parse, nine Lex
tests, five APINotes, three ASTMatchers and three Edit units.

I built the missing LLVMTestingAnnotations and LLVMFrontendHLSL
archives and generated `AttrDocTable.inc`, `Opcodes.inc` and
`OpenCLBuiltins.inc` with the recorded TableGen commands. Running
the compiler's `-M` dependency scan on all 356 readers selected 845
source paths under `src/clang/` and 69 generated paths under
`build/tools/clang/`. Of these 914 paths, 318 are common with
[the Format rung](../ladder-2-format/REPORT.md), exactly the BasicTests
inputs. The other 103 Format-specific files on that tree lie outside
this closure.

The unmoved build compiled all 356 units and linked both test binaries.
BasicTests listed 84, passed 81, failed zero and skipped three. LexTests
listed and passed 122, with zero failures or skips.

## Extending the four renames

The 252 additional readers use 26 old spellings outside the original
closure. To keep the inherited files fixed, I ran Slip on an auxiliary
copy of the original 356-reader closure, with the front-end workaround
below. After each success I compared all 318 common inputs byte for byte
with the corresponding earlier rename commit. I transferred only the
new edits from Slip to the working tree, one commit per name. There
were no mismatches and no manual substitutions.

| Name | Prior places | New places | Total places | Files changed by Slip | Files with new edits |
|---|---:|---:|---:|---:|---:|
| TargetOptions | 137 | 15 | 152 | 46 | 8 |
| isASCII | 26 | 3 | 29 | 5 | 2 |
| isDigit | 26 | 6 | 32 | 12 | 3 |
| isHexDigit | 20 | 2 | 22 | 6 | 2 |

The identifier suffix is `_clang`. The class added seven pairs of
construction and type uses in Lex tests, plus one type use in
`ParseStmtAsm.cpp`. The 11 added function uses are calls. The
explicit `llvm::isDigit` reference in `SemaModule.cpp` was untouched.
As before, `--write-unjudged` on `isDigit` covered two calls inside
disabled assertions. Neither was new.

All 914 paths matched the auxiliary replay. I also replayed the
[namespace and matcher scripts](../ladder-2-format/REPORT.md) on that
copy. All 421 inherited paths then matched the working tree. The
inherited totals include one language edit (91 places), one missing
namespace-rename capability and two tool defects. That namespace edit
also bypassed a diagnostic defect. The other workaround changed one
test matcher. No Format-only file enters the Lex migration database.

## Cost of the replays

Every rename builds a new closed-world plan, maps all 356 readers and
runs verification over all 356 again, even for two added uses.

| Attempt | Exit | Wall s | CPU s | Map s | Verify s | Coordinator GiB | Worker GiB | Total GiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| TargetOptions, original | 1 | 1934.18 | 7698.03 | 389.32 | 1537.35 | 0.074 | 2.178 | 6.429 |
| TargetOptions, reordered | 0 | 1898.54 | 7562.29 | 387.50 | 1504.39 | 0.076 | 1.968 | 5.881 |
| isASCII | 0 | 2071.83 | 8241.92 | 383.70 | 1680.87 | 0.073 | 2.034 | 7.530 |
| isDigit | 0 | 1751.99 | 6969.46 | 385.87 | 1358.83 | 0.073 | 2.065 | 7.041 |
| isHexDigit | 0 | 1777.11 | 7069.07 | 386.75 | 1382.77 | 0.073 | 1.834 | 6.787 |

Successful commands took 7,499.47 wall seconds and 29,842.74 CPU
seconds. Wall and CPU measure the rename command after the separate
plan command. CPU sums user and system time including children.
Map and verify are phase wall times from Slip's stored run records.
[Rename memory samples](rename-samples.tsv) use the same one-minute
sampling method as the migration.

All four successful maps reported 356 OK. Verification of the class
found 241 unchanged readers and 115 decided by the fresh-name rule.
For each function the split was 122 and 234. All four ended in
`verified_by_outcome`. Each command used `--plan`, `--free-in llvm`,
`--write`, all 914 owned paths, four job slots and a 9 GiB budget.

## Front-end defect in the wider rename

The first `TargetOptions` request exited 1 in state `not_verified`
and wrote nothing. Its map accepted 355 readers and diagnosed
`clang/lib/AST/ParentMapContext.cpp`. The proposed 152 edits in 46
files therefore could not be applied. The other 355 readers comprised
240 unchanged and 115 decided by the fresh-name rule.

### One-file reduction

```cpp
#include <memory>
struct Owner {
  struct Impl;
  std::unique_ptr<Impl> p;
  ~Owner();
};
Owner::~Owner() = default;
struct Owner::Impl {};
```

`g++-13 -std=gnu++23 -fsyntax-only a.cpp` exited 0. On the same
standard `slip parse` exited 1 with this diagnostic.

```text
bits/unique_ptr.h:97:16: invalid application of 'sizeof' to an incomplete type 'Owner::Impl'
```

The front end instantiates the deleter before the nested class is
complete. In the actual reader, the constructor, defaulted destructor
and `clear()` calling `Parents.reset()` were at lines 22–26. The class
body ended at line 285. I tried all three ways to move just two of the
definitions below the class. Each diagnosed the same incomplete type,
`clang::ParentMapContext::ParentMap`. Moving all three worked.

### Local workaround

One source commit moves the contiguous block of three definitions
unchanged below the class. The front end parsed the reordered unit and
g++ 13.3 rebuilt it with its baseline command. This is a front-end
workaround, separate from the language edit and from Slip's renames.

## Turn 1 — a lookup failure before judgment

The first turn could not map `clang/lib/AST/Stmt.cpp`. All four
renames had already been applied. The first line of the steps file
checks `rename clang::TargetOptions TargetOptions_clang class`.
The pass exited 3 before producing a summary, a list or a patch.
Conflict and gap counts are unavailable. There was no reader judgment.

### Tool defect — lookup of an overloaded member address

In `Stmt.cpp:267` the call at issue is the unqualified
`implements_children(&type::children)` inside `is_good`. For
`WhileStmt`, overload resolution selects a pointer to a non-const
member function returning `llvm::iterator_range<clang::StmtIterator>`.
The diagnostic concerns the call to the helper template, whose body
just constructs a result.

This three-line reduction requires no headers.

```cpp
namespace clang { struct Node { void f(); void f() const; }; }
template<class T> void check(void (T::*)()) {}
int main() { check(&clang::Node::f); }
```

Both GNU++17 and GNU++23 compile under g++ 13.3. In each case the
compilation database has a single entry in the working directory for
`/usr/bin/g++-13 -std=gnu++23 -c a.cpp -o a.o`, substituting
`-std=gnu++17` for the earlier standard. With an empty steps file and
a fresh store, both runs exited 1 at the initial fold.

```bash
SLIP_HARNESS=1 slip migrate run --db db.json --from clang --to llvm \
  --closed-world --placement-assumptions --judged-control --outcome-digest only \
  --max-rounds 12 --owned "$PWD/a.cpp" --relative-to "$PWD" \
  --unlisted-readonly --steps steps --store store --patch patch \
  --rounds-dir rounds --summary summary.json --memory 9G
```

```text
slip: failed: a.cpp: lookup_unknown: check<clang::Node>(void (clang::Node::*)()) has an argument-dependent lookup that is not whole (not-searched; `spec/migrate.md` §2.2, kind 7)
```

### Tool defect — an unmapped reader prevents the list

Add this fourth line to the same source.

```cpp
namespace clang { struct Renamed {}; }
```

With `rename clang::Old Renamed class` as the only step, the reduced
run exits 3 after the lookup failure. The full run gave the same
message.

```text
slip: migrate run: `rename` in line 1 of the steps file is not checkable: no declaration of 1 reader(s) is recorded
```

With no step the reduced run exits 1 with `fold_error` and no list.

### The full run with and without rename checks

I repeated the same command with an empty steps file and a fresh
store, before changing any source. The 914 inputs matched byte for
byte and retained their timestamps. Removing the steps changed where
the run stopped. It still produced no list.

| Steps | Exit | Stop | Judgments | List | Seconds | Coordinator GiB | Worker GiB | Total GiB |
|---|---:|---|---:|---|---:|---:|---:|---:|
| Four rename checks | 3 | Rename check, no summary | 0 | No | 821.73 | 0.018 | 0.933 | 2.717 |
| Empty | 1 | `fold_error`, 356 undecided | 0 | No | 841.59 | 0.196 | 0.833 | 2.989 |

Both reported the following first diagnostic (directory normalized).

```text
slip: failed: src/clang/lib/AST/Stmt.cpp: lookup_unknown: (anonymous namespace)::implements_children<clang::WhileStmt>(llvm::iterator_range<clang::StmtIterator> (clang::WhileStmt::*)()) has an argument-dependent lookup that is not whole (not-searched; `spec/migrate.md` §2.2, kind 7)
```

The empty-steps run is a control, excluded from the migration turn
count. The failed unit should be reported as an actionable item even
when its declarations are unavailable to a rename check.

### Local workaround for turn 2

I qualified one call in the macro definition at `Stmt.cpp:267` as
`::implements_children(&type::children)`. The leading `::` selects
the existing helper without argument-dependent lookup. No generated
file changed. The unit rebuilt with g++ and mapped successfully in a
one-reader survey. I committed the qualification separately and
restored the four checks for turn 2. Both tool defects remain open.

## Turn 2 and the placement survey

tool: 59865355d8205ccd915785b157996ca5c20e3fea + unreviewed WP-1001 at 0ac79db5d477.

I stopped the original turn 2 during the placement survey. After
896.51 seconds in this phase only seven of 356 readers had returned.
The last result had been written more than ten minutes earlier. Four
workers were active. The coordinator received SIGTERM and reported
killing all four workers. I verified that no Slip process remained and
that the slots were free. This was a manual stop. Memory did not
trigger it. The original run took 2,138.29 seconds including the map
and preliminary passes.

I repeated turn 2 in a fresh store on the same tree, with identical
steps and arguments. The local merge was
`22c32c24683615f11c5f42c31fdca6db33a57706`, tree
`d1010a1e5d286d778c72d911815cb3c1a534107a`. Its second parent was
`0ac79db5d47721cea39bea8992c129801ab048fd`. Both tools used the same
Kiln commit. The second parent also incorporated intervening changes
on main. The comparison measures the complete merge. The original run
was stopped without a stack sample. The profile below uses the merge.

### Survey timing

tool: 59865355d8205ccd915785b157996ca5c20e3fea + unreviewed WP-1001 at 0ac79db5d477

The following table distinguishes the original tool from the local
merge. All survey times except the last column start at phase entry.
The last column measures the interval between the first and last
shards written, the convention used for the earlier 159 s figure.

| Run | Map s | Shards | First s | First 16 s | Last written s | Survey elapsed s | First to last s |
|---|---:|---:|---:|---:|---:|---:|---:|
| Format, original | 169.36 | 168/168 | 3.99 | 32.80 | 163.13 | 163.13 | 159.13 |
| Lex, original | 830.01 | 7/356 | 64.10 | — | 288.52 | 896.51 | 224.42 |
| Lex, unreviewed merge | 838.79 | 7/356 | 25.81 | — | 83.47 | 181.33 | 57.66 |

The merge returned the same seven readers sooner. It missed the
sixteen-shard threshold at three minutes. The guard terminated the
coordinator, which stopped all four workers. No process remained.
The two unfinished readers active from the start of the phase were
`SemaExpr.cpp` and `SemaDeclCXX.cpp`. The other two were
`SemaTemplate.cpp` and `SemaCodeComplete.cpp`. Neither run shows
how long the full Lex survey would take.

The [single-reader survey profile](survey-profile.md) includes the
GDB stacks for the slow reader and the counters for both readers.

## Format control

tool: 59865355d8205ccd915785b157996ca5c20e3fea + unreviewed WP-1001 at 0ac79db5d477

I repeated the final 168-reader Format turn on its saved tree. The
input inventory and the four rename checks matched byte for byte.
The control used a fresh store. Both runs published 2,392 of 2,392
after two judgments, with all 168 readers accepted.

| Artifact | Byte comparison |
|---|---|
| `rounds/conflicts.json` | Absent in both |
| `final.patch` | Identical, 4,740,709 bytes |
| `summary.json` | Different |

Both patches have SHA-256
`dea7994e5de3e48a15063e12eb17cef4a239e12d83276be7055364e4a6e957a2`.
A recursive comparison of the summaries found changes to `overlay`
identifiers, `edit_set_id`, elapsed and CPU times, and peak RSS.
No other field differed, including the entire reader array.
The comparison establishes patch and reader equality for this input.
The raw summaries differ even after excluding resource measurements.

The control took 1,546.63 s overall, including 170.22 s to map.
The survey wrote its first shard after 4.24 s, its sixteenth after
23.24 s and its last after 138.45 s (134.21 s first to last).
The corresponding original run took 1,564.90 s overall.

## Method

Each pass used a fresh store, four job slots, a 9 GiB engine budget,
`--closed-world --placement-assumptions --judged-control`,
`--unlisted-readonly`, `--max-rounds 12` and `--outcome-digest only`.
No compiler comparison or spelling query was requested. The four
steps checked the existing renames. Neither turn reached judgment.

[Memory samples](samples.tsv) give resident sizes at one-minute intervals.
Total is the sum of simultaneous process RSS values, which can count
shared pages more than once. Each peak is the maximum of its own column.
The pool column gives shared usage less inactive file pages for
comparison with earlier runs. Pass times exclude the baseline, source
preparation, patch application, build, link and tests.

### Reading the sample files

In `samples.tsv`, `digest1` is turn 1, `without-check` is its
empty-steps control, `original2` is turn 2 on the starting tool and
`digest2` is its repeat on the unreviewed merge. The two controls
do not increase the turn count.

## Next larger closures

Each row adds the named target to the same 104 BasicTests units and
counts shared objects once.

| Target | Target alone | Shared with BasicTests | Union |
|---|---:|---:|---:|
| ClangSupportTests | 457 | 95 | 466 |
| ClangDriverTests | 464 | 95 | 473 |
| RewriteTests | 505 | 95 | 514 |
