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

## Turn 4

**Two judgments completed. No conflict list was written.** The first
judgment began at 7,227.09 s (120 min 27 s), finished verification at
7,697.02 s and wrote its decision record at 7,708.10 s. The second
record followed at 8,819.41 s. Both verifications covered all 356
readers. The memory guard sent SIGTERM at 8,880.02 s, before the
150-minute limit. The process did not exit on its own. The wrapper
returned 241 after 8,880.63 s. The last progress report was **16 of
229 readers** with four running in definition-set re-read 4, 30.17 s
into that step. There was no summary or patch. Item, conflict, gap,
blocked-reader, acceptance and root-label counts are unavailable.

Slip `8c7e7c25cff38d670e1305ee0da43c609f01e774` pinned Kiln
`58f15ae50cba7a6a2ea77d9627c485bd3b71878d`. The [turn 3](turn-3/REPORT.md)
command matched after substituting the binary and output paths. The
356-unit database, 914 owned inputs, four rename checks, compiler
wrapper, four workers, 9 GiB setting and memory guard were unchanged.
The stand-in retained the definition order adjustment in
`ParentMapContext.cpp`. Neither run used `--rebuilt` or enabled
`SLIP_TRIAL_REACH_HOLDS`. Input checks matched again after the stop.
The three plans recorded provisional mover counts of 5,177, 4,694
and 4,693. No decisions were applied.

### Resident memory

The first pre-image map completed all 356 units. At the old stop
point of 32 shards, coordinator RSS fell from 10.383 to 1.707 GiB.
The later peak came during the second judgment's compiled comparison
step, which had zero compiler readers. Coordinator RSS reached
12.305 GiB at 8,819.66 s, within a second of the second decision
record. The samples establish the timing, without identifying a
particular allocation. Pool use less inactive file pages was 14.188
and 14.214 GiB on consecutive minute checks. The kernel OOM kill
count did not increase. All 16 job slots were available after exit.

The table uses GiB and the same sampling rules as turn 3. Phase-end
measurements use the last sample inside the phase. The basis and
shard values use the nearest sample. Simultaneous sums may count
shared pages more than once. Each peak is measured independently.

| Point | Turn 3 | Turn 4 |
|---|---:|---:|
| Coordinator, Qualified survey end | 0.461 | 0.307 |
| Coordinator, First basis written | 2.074 | 0.440 |
| Coordinator, End of map.1 | 2.202 | 0.543 |
| Coordinator, First sample after pre-image start | 10.398 | 1.707 |
| Coordinator, Pre-image shard 1 | 10.381 | 1.707 |
| Coordinator, Pre-image shard 10 | 10.383 | 1.707 |
| Coordinator, Pre-image shard 20 | 10.383 | 1.707 |
| Coordinator, Pre-image shard 32 | 10.383 | 1.707 |
| Coordinator peak, minute samples | 10.383 | 11.706 |
| Coordinator peak, one-second samples | 10.456 | 12.305 |
| Coordinator peak VmHWM | 10.473 | 12.305 |
| Largest worker VmHWM | 1.718 | 1.975 |
| Simultaneous RSS peak, minute samples | 11.434 | 12.244 |
| Simultaneous RSS peak, one-second samples | 13.322 | 13.302 |

### Phase times

Seconds from the stored worker phases allow a direct comparison. The
turn 3 pre-image duration covers only 32 completed shards. The gap
between map.1 and pre-image start fell from 135.92 to 63.79 seconds.
A dash indicates that turn 3 never reached the phase.

| Worker phase | Turn 3 s | Turn 4 s | Turn 4 completed |
|---|---:|---:|---:|
| Initial survey | 804.40 | 847.18 | 356 / 356 |
| Survey discovery | 186.57 | 189.70 | 356 / 356 |
| Survey check | 168.97 | 169.15 | 356 / 356 |
| Survey rediscovery | 37.89 | 38.27 | 83 / 83 |
| Qualified survey | 2,058.36 | 662.70 | 356 / 356 |
| Plan 1 discovery | 318.94 | 315.66 | 356 / 356 |
| Plan 1 check | 178.18 | 177.84 | 356 / 356 |
| Plan 1 rediscovery | 104.87 | 104.20 | 122 / 122 |
| Plan 1 map | 4,405.24 | 876.62 | 356 / 356 |
| First pre-image map | 91.76 | 425.36 | 356 / 356 |
| Plan 2 discovery | — | 314.22 | 356 / 356 |
| Plan 2 check | — | 178.03 | 356 / 356 |
| Plan 2 rediscovery | — | 105.77 | 126 / 126 |
| Plan 2 map | — | 860.23 | 356 / 356 |
| Plan 3 discovery | — | 315.20 | 356 / 356 |
| Plan 3 check | — | 176.90 | 356 / 356 |
| Plan 3 rediscovery | — | 105.31 | 126 / 126 |
| Plan 3 map | — | 866.05 | 356 / 356 |
| Verify 1 | — | 469.57 | 356 / 356 |
| Verify 2 | — | 590.27 | 356 / 356 |

### Turn 4 step log

These are the tool's own elapsed times, including setup and closing
work around worker phases. The last row is partial. RSS is the
coordinator reading at the end of each step. The comparison rows ran
with zero compiler readers.

| Step | Seconds | RSS (MiB) |
|---|---:|---:|
| steps file | 0.017 | 9 |
| store | 0.002 | 9 |
| database | 0.132 | 16 |
| compilers | 0.702 | 17 |
| survey | 847.463 | 20 |
| survey, read | 14.632 | 256 |
| survey, placement discover | 189.764 | 297 |
| survey, placement check | 169.192 | 313 |
| survey, placement rediscover | 38.311 | 315 |
| survey, with placements | 664.027 | 352 |
| fold 1 | 5.973 | 451 |
| plan, placement discover | 315.737 | 512 |
| plan, placement check | 177.862 | 552 |
| plan, placement rediscover | 104.357 | 556 |
| plan 1 | 878.835 | 557 |
| plan 1, read | 27.372 | 1,351 |
| reduce 1 | 34.200 | 1,749 |
| plain map | 425.362 | 1,749 |
| plain map, read 1 | 7.684 | 1,749 |
| fold 2 | 6.319 | 1,720 |
| plan, placement discover | 314.303 | 1,720 |
| plan, placement check | 178.066 | 1,720 |
| plan, placement rediscover | 105.960 | 1,720 |
| plan 2 | 863.261 | 1,720 |
| plan 2, read | 28.388 | 1,720 |
| reduce 2 | 33.157 | 1,801 |
| plain map, read 2 | 6.333 | 1,801 |
| fold 3 | 6.817 | 1,801 |
| plan, placement discover | 315.397 | 1,801 |
| plan, placement check | 176.954 | 1,801 |
| plan, placement rediscover | 105.569 | 1,801 |
| plan 3 | 868.896 | 1,801 |
| plan 3, read | 30.271 | 1,801 |
| reduce 3 | 33.452 | 1,801 |
| plain map, read 3 | 6.898 | 1,801 |
| definition sets, re-read 1 | 201.023 | 1,801 |
| image 1 | 44.400 | 3,677 |
| judgment 1 | 469.935 | 4,135 |
| judgment 1, read | 5.305 | 5,982 |
| compiled comparison 1 | 10.220 | 8,052 |
| reduce 4 | 19.851 | 8,052 |
| definition sets, re-read 2 | 207.157 | 8,052 |
| image 2 | 7.899 | 8,052 |
| reduce 5 | 18.705 | 8,052 |
| definition sets, re-read 3 | 240.426 | 8,052 |
| image 3 | 7.614 | 8,052 |
| judgment 2 | 590.852 | 8,048 |
| judgment 2, read | 6.867 | 9,001 |
| compiled comparison 2 | 14.551 | 11,503 |
| reduce 6 | 23.398 | 11,504 |
| definition sets, re-read 4 | 30.172 | 11,504 |

## Turn 5

The run **ended on its own** at 115.67 minutes (6,940.30 s), exit 1.
The stop line was `judged control: budget_exhausted, 1 judgment(s)`.
The summary recorded `conflicts`. Slip wrote the list and published
no changes. The first judgment began at 107.70 minutes and finished
at 114.91. The list took 21.0 s. No resolution was applied.

Turn 4's Slip binary, database, steps, four workers and guards were
unchanged. The only added option was `--judge-rounds 1`. An unchanged
copy of turn 4's store supplied all 356 initial survey shards in 0.5 s.
Fresh run records show that Slip repeated placement discovery, checks
and rediscovery, the survey with placements, all three plan maps,
the plain map and verification. It read the same plain map three times
within turn 5. The database, steps and source tree matched after exit.

### Readers and causes

Of 356 readers, **21 were accepted, 7 refused and 328 not parsed**.
Every reader had a verdict. The outcome digest decided all 21 acceptances.
The [blocked reader counts](turn-5/blocked.tsv) assign each of the other
335 readers to one reason. For the 328 parse failures the table uses
the first diagnostic in that reader's unpublished rows. The most frequent
was undeclared `cast` in 111 readers.

- Two refused readers had both binding and finding rows, `Module.cpp`
  and `ASTSourceDescriptor.cpp`. The latter had an equal digest.
- Four lacked coverage for declaration order in the image,
  `Attributes.cpp`, `Builtins.cpp`, `TargetInfo.cpp` and `Targets/M68k.cpp`.
- The source of `CommentCommandTraits.cpp` had `StayInUnnamedNamespace`.

The log also printed `blocked by spelling denotes_other` five times.
Those lines do not increase the reader count.

| Item | Class | Total | Roots | Later items |
|---|---|---:|---:|---:|
| Conflict | Binding collision | 103 | 103 | 0 |
| Conflict | Declaration collision | 3 | 0 | 3 |
| Gap | Spelling | 4,657 | 63 | 4,594 |
| Gap | Proof | 616 | 616 | 0 |
| **All** | **106 conflicts and 5,273 gaps** | **5,379** | **782** | **4,597** |

[All 782 roots](turn-5/causes.tsv) are in list order, one per
`order = 1` item. Each has its ID, affected reader count, class, kind,
location, diagnostic or reason and witness. The two `digest_unknown`
items had no source location. Four `opening_not_written` items concerned
the image itself and each had zero readers. Counts overlap across roots.

The largest roots were invalid operands involving `SourceLocation`
in `Decl.h:526` (229), unknown `CanQualType` in `CanonicalType.h:228`
(212), and invalid `SourceLocation` operands in `stl_algobase.h:238`
(197) and `SourceManager.h:1232` (135).

### Memory and completion checks

At one-second sampling, both the coordinator peak and the simultaneous
sum across the process tree were 8.309 GiB, at 6,905.4 s during the
comparison step. The coordinator's kernel high-water mark was 8.678 GiB.
The guard did not intervene. A separate build stopped earlier at its
own memory threshold. The post-run slot check flagged one historical
lost token, although all 16 slots were available and no job held any.
The run's exit and input checks were verified separately.

## Turn 6

**24 accepted / 6 refused / 337 not parsed** of 367. **4,888 items** = 2 conflicts + 4,886 gaps (4,679 spelling with 60 roots, 207 proof). Unattributed 0. Wall time 110.37 minutes. Coordinator peak 4.849 GiB sampled, 4.924 GiB kernel high-water mark.

### What changed from turn 5

All 103 binding conflicts between `clang::Module` and `llvm::Module`
disappeared. Both remaining conflicts are second-order declaration
collisions, at `Basic/Specifiers.h:275:8` (`CallingConv`) and
`Basic/SyncScope.h:42:12` (`SyncScope`). Proof gaps fell from 616
to 207. Spelling roots fell from 63 to 60, although spelling items
rose from 4,657 to 4,679. The net reduction was 491 items.

On the 356 common readers the result was **23 / 6 / 327**. All 21
previous acceptances held. `Basic/ASTSourceDescriptor.cpp` went from
refused to accepted and `Basic/LangOptions.cpp` from not parsed to
accepted. No other common reader changed category. Of the 11 additional
readers, `tools/libclang/CXLoadedDiagnostic.cpp` passed and ten images
did not parse. Four readers report invalid `CXCursor` operands at
`tools/libclang/CXCursor.h:284:61`.

[All 267 first-order items](turn-6/causes.tsv) appear in list order.
Reader counts overlap. There are 58 spelling roots blocking parsing,
two opening reports and 207 proof roots (191 Changed, six Added, six
Removed, two DerivedIndeterminate and two digest_unknown). The other
4,621 items are later consequences. The ID column for turn 5 compares
exact IDs only. 261 recur, including 56 spelling and 205 proof roots.
Both surviving openings changed ID, so the comparison below uses
source locations. For each opening the TSV gives the total holder count
and all eight `held_by` examples returned by the tool as a JSON array.

### Four openings in the saved image

All four original opening tokens now introduce `llvm`. Slip wraps some
declarations separately in `clang`. Two `stay_not_honoured` reports
remain. The number of entities in an item and its holder count measure
different things.

| Original opening | Result and evidence |
| --- | --- |
| `AST/ASTFwd.h:17` | Still reported, `399beaaafd8880d8`. 74 entities, formerly 473. 555 holders. The first is `clang::IncrementalParser` at line 19, S2 through `Parse(llvm::StringRef)`. The image puts `class Decl;` back in `clang` there. |
| `AST/Attr.h:35` | Gone. `AttributeCommonInfo` at line 37 is in `llvm`. |
| `AST/Type.h:111` | Still reported, `915e9bdd44901483`. Two entities, formerly eight. Both `DeducedType` and `BoundsAttributedType` also appear in the ASTFwd item. 222 holders. First is `ASTContext` at line 113, S7 through `IncrementalParser`. |
| `AST/Type.h:1678` | Gone. The old `unkeyed_unit` report disappeared. The corresponding image opening is at 1686, with `ExtQualsTypeCommonBase` wrapped in `clang` at 1691. |

The old unknown `CanQualType` root at `AST/CanonicalType.h:228` is
gone. Both aliases are in `llvm` at image lines `AST/Type.h:139` and
`AST/CanonicalType.h:212`.

### Remaining failures

- **SourceLocation still stays.** The final S7 explanation now goes
  through friend `ASTWriter` at `Basic/SourceLocation.h:90` instead of
  `ASTReader` at 89. Both follow `ASTContext`, which follows
  `IncrementalParser`. The class at line 88 remains in `clang`, while
  free `operator==` and `operator<` at 189 and 199 are in `llvm`.
  Invalid operands involving this class account for the three largest
  roots at `AST/Decl.h:526` (239 readers), `bits/stl_algobase.h:238`
  (207) and `Basic/SourceManager.h:1232` (145).
- **Both using-directives remain.** `Basic/CharInfo.cpp:11` still says
  `using namespace clang::charinfo;` beside `llvm::charinfo::InfoTable`
  at 15. `Basic/Targets/X86.cpp:109` still says
  `using namespace clang::targets;` beside
  `llvm::targets::X86TargetInfo::setFPMath` at 111. Both images fail
  to parse. This run stopped before any second-judgment edits.
- **All four order refusals persist.** Root `97aad76a80aa5173`,
  `NotCovered(order of declarations changed)`, still covers
  `Basic/Attributes.cpp`, `Basic/Builtins.cpp`, `Basic/TargetInfo.cpp`
  and `Basic/Targets/M68k.cpp`. It now also covers `Basic/Module.cpp`.
- **CommentCommandTraits.cpp remains refused.** Root `b158cca38e0447b9`
  identifies `StayInUnnamedNamespace` for
  `clang::comments::(anonymous namespace)::Commands` at generated
  `clang/AST/CommentCommandInfo.inc:11:19`.

### Scope and checks

Slip `3c462023248535bb10b7f61527aaab99a2f2cb76` with Kiln
`a98f67119ddbfb93148c90370aa11a4c3443914f` used a fresh store, the
kit flags, four workers, a 9G memory setting, digest-only judgment
and `--judge-rounds 1`. An initial invocation rejected the obsolete
`--max-rounds 12` before store creation. Only that option was removed.

All 12 newly supported cases passed GCC 13 syntax checks.
`AST/ParentMapContext.cpp` already counted among the 356, so restoring
its original definition order and adding the other 11 gave 367 distinct
readers and 1,003 owned files. Its migrated image still fails to parse.
The four incomplete `LLJITBuilder` cases stayed out. The five renames
include `rename clang::Module Module_clang`. Slip verified the auxiliary
replay by outcome. The new files needed eight `TargetOptions` edits
in three files and 29 `Module` edits in nine. All 319 dependencies of
the extra readers matched the replay.

Slip planned twice, down from three times. Judgment began at minute
97.28 and finished at 109.77. The process exited on its own with code 1
and `judged control: budget_exhausted, 1 judgment(s)`. The summary
reported `conflicts`. The simultaneous process-tree peak was 7.115 GiB
at one-second sampling. The coordinator sampled peak fell from 8.309
to 4.849 GiB. The guard did not intervene. The database, steps and
source inputs matched after exit. No resolutions or patch were applied.

## Turn 7 (stopped at plan 1; the first fold answers it)

**tool 571ac0082e4d, not yet on main** · Kiln `f207dc27abc4` · 412 readers · 1,148 owned files · fresh store · four workers · digest only · three judgments allowed · no `--closed-world`.

**The first fold still ties 676 followers to two declared-only classes.** Adding 45 definition units fixed the former root. In the source survey, `lib/Interpreter/IncrementalParser.cpp` parsed with zero errors and 26 warnings. Its class now stays by S7 through `ASTContext`, which stays through `ASTWriter`. The same writer holds `SourceLocation`. For this migration, a rung cut from Clang cannot be closed short of nearly all of Clang.

### First fold

Of 1,975 stays by first rule, S1 accounts for 1,080, S2 for 212, S7 for 598, PhysicalFriend for 85 and S6 for zero. The table follows the recorded S7 and PhysicalFriend parent links, excluding the root itself. Only six S2 roots have followers. The last four are the first four zeroes in file order, tied with 202 others. Paths are relative to `clang/`. For a class defined in a header, the last column names a unit that brings it in.

| S2 root under `clang::` | Direct | All | Definition and unit |
| --- | ---: | ---: | --- |
| ASTWriter | 16 | 381 | `include/clang/Serialization/ASTWriter.h:88` via `lib/Serialization/ASTWriter.cpp` |
| ASTReader | 38 | 295 | `include/clang/Serialization/ASTReader.h:359` via `lib/Serialization/ASTReader.cpp` |
| CodeGen::EHScopeStack | 4 | 4 | `lib/CodeGen/EHScopeStack.h:94` via `lib/CodeGen/CGCleanup.cpp` |
| CodeGen::Address | 1 | 1 | `lib/CodeGen/Address.h:128` via `lib/CodeGen/CGCall.cpp` |
| CodeGen::CGDebugInfo | 1 | 1 | `lib/CodeGen/CGDebugInfo.h:58` via `lib/CodeGen/CGDebugInfo.cpp` |
| format_clang::parseConfiguration (MemoryBufferRef overload) | 1 | 1 | `lib/Format/Format.cpp:2010` |
| AttachDependencyGraphGen | 0 | 0 | `lib/Frontend/DependencyGraph.cpp:67` |
| AttachHeaderIncludeGen | 0 | 0 | `lib/Frontend/HeaderIncludeGen.cpp:138` |
| CodeGen::mergeDefaultFunctionDefinitionAttributes | 0 | 0 | `lib/CodeGen/CGCall.cpp:2049` |
| CreateASTDeclNodeLister | 0 | 0 | `lib/Frontend/ASTConsumers.cpp:178` |

### Stop and scope

The guard sent SIGTERM after 58.01 minutes, 475.5 seconds into plan 1. The last progress line reported 82 of 412, with 84 shards saved. Two consecutive minute samples of pool memory less inactive files exceeded 14 GiB, at 14.022 and 14.354 GiB. At the stop, anonymous memory was 4.319 GiB, active files 3.654 GiB and kernel memory 6.379 GiB. Cleanup of earlier stores and a directory scan coincided with the rise. The coordinator peaked at 0.656 GiB RSS and the simultaneous process tree at 6.343 GiB. No OOM kill occurred. Input checksums and the source tree were unchanged. The run stayed stopped. There was no judgment, image verdict, refusal list or order comparison.

### Preparation

- hand edits: 2 (Slip gap: rename of an enumeration). `CallingConv_clang` changed 112 places in 47 files and `SyncScope_clang` changed 34 places in one. A single-reader probe returned `refusal subject_unsupported: clang::CallingConv` and six unsupported reference roles, with zero edits.
- tool defect sidestepped: 2 renames written from Slip's candidate patch; 1 reader of 45 (`lib/CodeGen/CodeGenAction.cpp`) not accepted by the rename's judge (indeterminate), all spelling obligations passed. [Both rename reports](turn-7/rename-refusal.md) cover the same findings. The patches extended TargetOptions at 43 places in 12 files and Module at 127 places in 16 files. In the move's source survey CodeGenAction.cpp parsed with zero errors and 39 warnings.
- Two uses in `CommentToXML.cpp` needed the inherited `format_clang` spelling. GCC 13 built 36 objects covering all 72 touched files before the move. No link or test was attempted.
