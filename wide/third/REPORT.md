all of clang, renamed tree, 1242 units (0 left out), 64 CPUs, tool 796d7b4c56a2 (front end f207dc27abc4): first judgment y at minute 104.9 (began 78.1); judgments 1 complete, the second cut at 1160 of 1242 readers; ended by itself n (exit 143, SIGTERM at minute 160 by the script); list n: items, roots, conflicts and gaps not known; first judgment: readers accepted 69, refused 64, image not parsed 1109, without a verdict 0 (74 of the 1109 were cut short); stayers 3 of 14494; plan rounds before the judgment 2; top process peak 19.6 GiB (the tool's figure); all processes peak 81.4 GiB (sampled)

# The third pass over all of clang: the renamed tree and today's tool

**The pass reached its first judgment, but it wrote no list.** The judgment began at minute 78.1, 22 minutes earlier than in the second pass. The script stopped it at its bound of 160 minutes, inside the second judgment. By my estimate that judgment lacked about 4 minutes. The roots that are left are therefore not known; what the first judgment recorded is below.

- **The cures show in the fold.** 3 entities stay, against 730. No class stays through a `friend` line any more.
- **The renamed names are gone** from every error of the first judgment.
- **The number of accepted readers did not move:** 69, as before. 1,109 images do not parse (then 1,163), and all of them begin with one of only five errors.
- **The second judgment was going better.** Of its 1,160 finished readers, 313 images parse; 112 of the same readers did in the first. No image was lost.
- **The second judgment ran 9 workers on 64 CPUs**, because of the memory budget. That is why it did not finish.

Every figure is from **one run**. Minutes count from the start of `slip migrate run`. Nothing was repeated, resolved or cured. "Second pass" is `wide/rerun/REPORT.md`.

## Labels

x86_64 (AMD EPYC 9555P, 64 CPUs), container of 109 GiB; LLVM and clang 19.1.7 with `three-headers.patch` and the renames of `wide/renames` (tree `a2ddd68dfeb1957b1157ed34795ce1bec2be6bbd`); `-std=gnu++23`; GCC 13, the front end reads libstdc++ 13 (`front_end_reads<13, 20250514>`); clang level 22; `clang` -> `llvm`, destination **full**; all of clang selected, 189 owned folders.

- Tool `796d7b4c56a2b51660f05974f3d50c2b0b6b09b5`, front end `f207dc27abc40e85ba0a8017655d75ff0a77b5b0`, profile `release`. The second pass had tool `422e609c399f` and the tree without renames, so every comparison is between two tools **and** two trees.
- Flags: `--placement-assumptions --judged-control --judge-rounds 3 --outcome-digest only --unlisted-readonly --memory 72G`, no `-j`. **None had to be dropped.** `slip migrate run --help` does not describe this command, so each flag was tried on a small input instead. The second pass had `--judge-rounds 1`.
- Steps file: the six renames that a `rename` line can carry (`wide/third/steps`). The two enums were renamed by hand in the tree and have no line.
- Set-up, not in the figures: tool 3.6 minutes, stand-in 4.1, survey by `slip parse` 5.9 (1,242 of 1,242 units parse).
- Afterwards no process of the tool was left, the job slots showed `over` 0 and `lost` 0, and the kernel had killed nothing.

## (b) Beside the second pass

| | Second pass | This run, judgment 1 | This run, judgment 2 (cut) |
|---|---|---|---|
| Units (left out) | 1,236 (6) | 1,242 (0) | 1,160 finished of 1,242 |
| Readers accepted | 69 | 69 | not known |
| Readers refused, image parses | 4 | 64 | not known |
| Images that parse (the two above) | 73 | 133 | 313 of 1,160 |
| Images that do not parse | 1,163 | 1,109 | 847 of 1,160 |
| Items / roots / conflicts | 16,227 / 877 / 48 | no list | no list |
| Stayers | 730 of 14,485 | 3 of 14,494 | the same fold |
| - pins | 77 | 3 | |
| - S2 | 3 | 0 | |
| - S7 | 565 | 0 | |
| - friend | 85 | 0 | |
| Judgment began / was read at minute | 100.5 / 124.1 | 78.1 / 104.9 | 106.8 / - |
| Top process, peak by the tool | 15.3 GiB | 19.6 GiB (whole run) | |
| All processes, sampled peak | 77.7 GiB | 81.4 GiB (whole run) | |

The readers of this run are counted from the tool's record of the judgment, not from a list: distinct readers with a parse error, distinct readers with another finding, and the rest as accepted.

**What the search changed between the two judgments.** It made two more images, without a new plan round: 194,559 edits became 196,138 (+1,579). The log does not say which. The readers that parse now show the effect:

| Images that parse now | Their first error in judgment 1 |
|---|---|
| 148 | expected namespace name |
| 53 | use of undeclared identifier 'clang' |

| Images that still do not parse | Their first error in judgment 1 |
|---|---|
| 548 | forward declaration of class cannot have a nested name specifier |
| 167 | redefinition of 'StringLiteral' |
| 76 | expected namespace name |
| 47 | redefinition of 'Type' |
| 7 | use of undeclared identifier 'clang' |
| 2 | (file not matched) |

## (c) Did the cures show

- **`clang::IncrementalParser` moves.** It is in no stay of either fold.
- **Classes that stay through `friend` lines: none.** The last fold has three stays, all pins.
- **Conflicts: not known without a list.** The renamed names `CallingConv`, `SyncScope`, `format`, `TargetOptions`, `isASCII`, `Module`, `isDigit` and `isHexDigit` occur in **0** errors of the first judgment. Other names collide now, see the next section.
- **The four openings.** The tool records only the openings that it does not write.

| Opening | Now | Pins it holds (second pass) |
|---|---|---|
| `AST/ASTFwd.h:17` | not among the unwritten | 0 (74) |
| `AST/Type.h:111` | not among the unwritten | 0 (2 movers) |
| `UncheckedOptionalAccessModel.cpp:38` | still not written, `unkeyed_unit` | 2 (2) |
| `SolverTest.h:17` | still not written, `stay_not_honoured` | 1 (1) |

- **`place_read_two_ways`: not known.** These items are made with the list. Then, 146 of 147 were in `AST/StmtNodes.inc`; the same file now gives the most frequent first error.

## (d) What the first judgment says in place of the list

These tables count **errors and images, not roots**. One error can follow from another. `analysis/first-judgment.md` has them in full, with the 25 errors that most images have.

### The first error of each image that does not parse

There are only five different ones. The place is the one with most images.

| Images | First error | Its most frequent place | Images there | One reader |
|---|---|---|---|---|
| 576 | forward declaration of class cannot have a nested name specifier | `build/tools/clang/include/clang/AST/StmtNodes.inc:388` | 576 | `c95df772e634` |
| 248 | expected namespace name | `src/clang/include/clang/Frontend/CommandLineSourceLoc.h:126` | 48 | `src/clang/lib/ARCMigrate/ARCMT.cpp` |
| 172 | redefinition of 'StringLiteral' | `src/clang/include/clang/AST/Expr.h:1775` | 172 | `src/clang/lib/AST/ASTImporter.cpp` |
| 65 | use of undeclared identifier 'clang' | `src/clang/lib/Driver/ToolChains/Arch/ARM.cpp:18` | 1 | `src/clang/lib/Driver/ToolChains/Arch/ARM.cpp` |
| 48 | redefinition of 'Type' | `src/llvm/include/llvm/IR/Type.h:45` | 35 | `src/clang/lib/CodeGen/CGAtomic.cpp` |

What each looks like to me. **These are readings, not findings:**

- **`StmtNodes.inc:388`** is `ABSTRACT_STMT(FULLEXPR(FullExpr, Expr))`. The class name goes to a macro that forward-declares it. The errors (`no class named 'FullExpr' in namespace 'llvm'`, and `pasting formed 'WalkUpFrom::'` elsewhere) look as if the argument now has a qualified name, which a forward declaration and a `##` cannot take.
- **`expected namespace name`** is at lines such as `using namespace clang;`: the line is kept while nothing is left in `clang`. The second judgment had cleared 148 of these images.
- **`use of undeclared identifier 'clang'`** looks like the same cause at a qualified name. The second judgment had cleared 53.
- **`redefinition of 'StringLiteral'`** and **`redefinition of 'Type'`** look like true collisions of names, of the kind that `wide/renames` cured for others: `llvm` has both already.

Names that collide in `llvm`, by the errors `redefinition of ...`:

| Images | First error of | Text | Places |
|---|---|---|---|
| 172 | redefinition of 'StringLiteral' | `src/clang/include/clang/AST/Expr.h:1775` | 172 | `src/clang/lib/AST/ASTImporter.cpp` |
| 48 | redefinition of 'Type' | `src/llvm/include/llvm/IR/Type.h:45` | 35 | `src/clang/lib/CodeGen/CGAtomic.cpp` |
| 799 | 799 | redefinition of 'StringLiteral' | `src/clang/include/clang/AST/Expr.h:1775` | `class StringLiteral final` |
| 313 | 313 | redefinition of 'ArrayType' | `src/llvm/include/llvm/IR/DerivedTypes.h:371` | `class ArrayType : public Type {` |
| 313 | 313 | redefinition of 'FunctionType' | `src/llvm/include/llvm/IR/DerivedTypes.h:103` | `class FunctionType : public Type {` |
| 313 | 313 | redefinition of 'PointerType' | `src/llvm/include/llvm/IR/DerivedTypes.h:646` | `class PointerType : public Type {` |
| 799 | 172 | redefinition of 'StringLiteral' | `src/clang/include/clang/AST/Expr.h:1775` |
| 313 | 0 | redefinition of 'ArrayType' | `src/llvm/include/llvm/IR/DerivedTypes.h:371`, `src/clang/include/clang/AST/Type.h:3539` |
| 313 | 0 | redefinition of 'FunctionType' | `src/llvm/include/llvm/IR/DerivedTypes.h:103`, `src/clang/include/clang/AST/Type.h:4277` |
| 313 | 0 | redefinition of 'PointerType' | `src/llvm/include/llvm/IR/DerivedTypes.h:646`, `src/clang/include/clang/AST/Type.h:3160` |
| 313 | 48 | redefinition of 'Type' | `src/llvm/include/llvm/IR/Type.h:45`, `src/clang/include/clang/AST/Type.h:1829` |
| 313 | 0 | redefinition of 'VectorType' | `src/llvm/include/llvm/IR/DerivedTypes.h:403`, `src/clang/include/clang/AST/Type.h:3990` |
| 99 | 0 | redefinition of 'BinaryOperator' | `src/clang/include/clang/AST/Expr.h:3860`, `src/llvm/include/llvm/IR/InstrTypes.h:188` |
| 99 | 0 | redefinition of 'UnaryOperator' | `src/clang/include/clang/AST/Expr.h:2186`, `src/llvm/include/llvm/IR/InstrTypes.h:106` |
| 95 | 0 | redefinition of 'ConstantExpr' | `src/clang/include/clang/AST/Expr.h:1075`, `src/llvm/include/llvm/IR/Constants.h:1084` |
| 8 | 0 | redefinition of 'Value' | `src/clang/include/clang/Interpreter/Value.h:93`, `src/llvm/include/llvm/IR/Value.h:74` |
| 167 | redefinition of 'StringLiteral' |
| 47 | redefinition of 'Type' |

By my reading they are new here because more classes move: `clang::Type` and others move now.

### Readers refused although their image parses: 64

A reader can have several kinds.

| Readers | Findings | Reason: kind | Most frequent place, node | One reader |
|---|---|---|---|---|
| 64 | 208 | finding: Removed | `src/clang/include/clang/Tooling/Inclusions/IncludeStyle.h:174` static_assert  (56) | `src/clang/lib/AST/CommentParser.cpp` |
| 64 | 255 | finding: Added | `:0`   (255) | `src/clang/lib/AST/CommentParser.cpp` |
| 63 | 5706 | finding: Changed | `src/llvm/include/llvm/Support/ErrorOr.h:184` DeclRefExpr  (63) | `src/clang/lib/AST/CommentParser.cpp` |
| 43 | 174 | finding: DerivedIndeterminate | `src/llvm/include/llvm/Support/HashBuilder.h:208` substitution unaccounted substitution/unaccounted (83) | `src/clang/lib/Format/BreakableToken.cpp` |
| 2 | 6 | finding: DerivedChanged | `src/llvm/include/llvm/Support/FormatVariadicDetails.h:83` declarations  (3) | `src/clang/lib/Tooling/Inclusions/HeaderIncludes.cpp` |

18 more refutations name no reader: 13 places of `StringLiteral` in `AST/Decl.h` (`binding`), and `ownership_merge` for `llvm::Type`, `FunctionType`, `PointerType`, `ArrayType` and `VectorType`.

`counts.py` has no summary or conflicts to print for a stopped run; what it gives is `analysis/counts.txt`. Items by class, `digest_unknown_reasons`, and the 25 roots that block most readers all need the list and are missing.

## (e) Why there is no list

- **Where it was:** `[judgment 2]`, 3,203 s after its start, 1,160 readers finished, 9 running, 73 not started.
- **The log's last lines:**

```
slip: [judgment 2] 1138 of 1242, 9 running, 3151 s, top process 15714 MiB
slip: [judgment 2] 1151 of 1242, 9 running, 3181 s, top process 15714 MiB
slip: interrupted in [judgment 2] after 3202.6 s
slip: signal 15: killed 9 child process(es), returned 8 jobserver token(s)
```

- **It was not stuck.** It finished 0.36 readers a second to the end (0.40 in the last ten minutes), so no stack samples were taken.
- **When it would have ended (estimate).** Judgment 2 would have ended near minute 164. With a list straight after it, the pass would have ended near minute 167. With a third judgment as slow as the second, near minute 227.
- **What held it back was memory, not CPUs.** Every judgment worker peaked at 6.2 GiB, whatever its file (second pass: 4.6). The top process held 15.3 GiB. 72 GiB less that leaves room for 9 such workers, and 1,155 starts waited for the budget. The first judgment ran up to 36 at once and used 18 CPUs on average; the second used 9.
- The equal peaks suggest that each worker loads the same large input. The file with the image's edits is 1.5 GiB; that it is this file is a guess.
- With `--judge-rounds 1`, as in the second pass, the list would have come after the first judgment, near minute 108 (estimate).

## (f) Time and memory by step

| Step | From minute | Wall, s | Units or items | CPU s a unit | Workers at once | Top process at its end, MiB | Second pass: from minute | wall, s | CPU s a unit | top process, MiB | Wall / second pass |
|---|---|---|---|---|---|---|---|---|---|---|---|
| survey | 0.0 | 659 | 1,242 | 32.4 | 64 | 34 | 0.0 | 664 | 33.0 | 33 | 0.99 |
| survey, read | 11.0 | 56 | 1,242 | - | - | 650 | 11.1 | 32 | - | 543 | 1.75 |
| survey, placements: discover | 11.9 | 171 | 1,242 | 8.4 | 64 | 960 | 11.6 | 176 | 8.7 | 853 | 0.97 |
| survey, placements: check | 14.8 | 167 | 1,242 | 8.2 | 64 | 1056 | 14.6 | 172 | 8.5 | 949 | 0.97 |
| survey, placements: rediscover | 17.6 | 28 | 176 | 7.2 | 64 | 1064 | 17.4 | 28 | 7.5 | 957 | 1.00 |
| survey, with placements | 18.0 | 562 | 1,242 | 27.2 | 64 | 1069 | 17.9 | 576 | 28.1 | 962 | 0.98 |
| fold 1 | 27.4 | 23 | 1,242 | - | - | 1302 | 27.5 | 23 | - | 1197 | 1.00 |
| plan, placements: discover | 27.8 | 242 | 1,242 | 12.0 | 64 | 1302 | 27.9 | 261 | 12.8 | 1603 | 0.93 |
| plan 1 | 31.8 | 670 | 1,242 | 33.1 | 64 | 1319 | 36.0 | 716 | 34.6 | 1818 | 0.94 |
| plan 1, read | 43.0 | 36 | 1,242 | - | - | 2992 | 48.0 | 238 | - | 2603 | 0.15 |
| reduce 1 | 43.6 | 37 | 1,242 | - | - | 4225 | 51.9 | 208 | - | 3295 | 0.18 |
| plain map | 44.2 | 400 | 1,242 | 17.9 | 63 | 3913 | 55.4 | 437 | 15.6 | 3295 | 0.92 |
| plain map, read 1 | 50.9 | 2 | 1,242 | - | - | 4174 | 62.7 | 54 | - | 3335 | 0.04 |
| fold 2 | 50.9 | 24 | 1,242 | - | - | 3961 | 63.6 | 24 | - | 3252 | 1.00 |
| plan, placements: discover | 51.3 | 244 | 1,242 | 12.1 | 64 | 3652 | 64.0 | 270 | 13.4 | 3252 | 0.90 |
| plan, placements: check | 55.4 | 150 | 1,242 | 7.4 | 64 | 3652 | 68.5 | 166 | 8.2 | 3252 | 0.90 |
| plan 2 | 57.9 | 685 | 1,242 | 33.2 | 64 | 3652 | 72.4 | 718 | 34.5 | 3252 | 0.95 |
| plan 2, read | 69.3 | 36 | 1,242 | - | - | 5424 | 84.3 | 245 | - | 3252 | 0.15 |
| reduce 2 | 69.9 | 38 | 1,242 | - | - | 5901 | 88.4 | 212 | - | 3421 | 0.18 |
| plain map, read 2 | 70.5 | 4 | 1,242 | - | - | 5510 | 92.0 | 54 | - | 3460 | 0.07 |
| definition sets, re-read 1 | 70.6 | 17 | 12 | 11.3 | 10 | 5510 | 92.9 | 17 | 11.3 | 3461 | 1.00 |
| image 1 | 70.9 | 434 | 194,559 | - | - | 9296 | 93.2 | 443 | - | 6372 | 0.98 |
| judgment 1 | 78.1 | 1562 | 1,242 | 22.7 | 31 | 9297 | 100.5 | 1378 | 18.6 | 6372 | 1.13 |
| judgment 1, read | 104.2 | 44 | 1,242 | - | - | 10986 | 123.5 | 35 | - | 7978 | 1.26 |
| compiled comparison 1 | 104.9 | 34 | 0 | - | - | 13338 | 124.1 | 37 | - | 13093 | 0.92 |
| reduce 3 | 105.5 | 11 | 1,242 | - | - | 14113 | - | - | - | - | - |
| image 2 | 105.7 | 29 | 196,138 | - | - | 13986 | - | - | - | - | - |
| reduce 4 | 106.1 | 11 | 1,242 | - | - | 14064 | - | - | - | - | - |
| image 3 | 106.3 | 26 | 196,138 | - | - | 16080 | - | - | - | - | - |
| judgment 2 (**cut**, 1160 finished) | 106.8 | 3203 | 1,242 | 24.7 | 9 | 15714 | - | - | - | - | - |
| plan, placements: rediscover | not in this run | - | - | - | - | - | 35.1 | 58 | 11.1 | 1818 | - |
| plan, placements: check (round 1) | not in this run | - | - | - | - | - | 32.2 | 170 | 8.5 | 1789 | - |
| plan, placements: rediscover | not in this run | - | - | - | - | - | 71.3 | 66 | 11.5 | 3252 | - |
| list 1 | not in this run | - | - | - | - | - | 124.7 | 98 | - | 13105 | - |
| publication | not in this run | - | - | - | - | - | 126.3 | 41 | - | 12519 | - |

- **The reads between plan and image are much faster.** Reading the plans, `reduce` and reading the map took 153 s in the two rounds together; the second pass needed 1,011 s. That is most of the 22 minutes gained before the judgment.
- **Steps the top process does alone: 848 s = 14.1 minutes** (second pass 1,746 s, which includes 138 s for its list and publication). The largest is `image 1`, 434 s, as slow as before.
- **Units started again: 93**, all in judgment 1. They were killed 101 times for the memory budget (second pass: 20 times) and cost 8.8 worker minutes. In every other step no unit was started twice.
- **Memory never passed 100 GiB.** The container's highest sample was 90.3 GiB (without file cache), in judgment 1.
- The top process peaked between judgment 1 and 2, while it made the images. It was at 15.3 GiB when stopped.

## (g) What was not measured

- **The list and all that comes from it:** items, roots, conflicts, gaps, `digest_unknown_reasons`, `place_read_two_ways`, the 25 roots.
- **Accepted and refused readers of the second judgment.** The log says only whether an image parses.
- **Which places the search edited** between the judgments, and whether a third judgment would have come.
- **Whether renames or tool made a difference seen here.** Both changed at once.
- **The extra check was left out:** `slip rename` of `clang::TargetOptions` on the tree without renames. It was meant for a pass that ends by itself by minute 150 of the work, and this one did not.
- The moved tree was not built.

## Files

- `run.sh`, `steps`: the pass. `collect.sh`: all tables (`stays.py`, `judgments.py`; `extras.py` needs a list and had none to read). `partial.py`: the tables of (d) from a judgment without a list. `rename-check.sh`: the extra check, not run.
- `analysis/`: `first-judgment.md`, `judgments.md`, `stays.md`, `steps.md`, `steps-beside.md`, `records.md`, `counts.txt`, `result.txt`.
