# WP-859: figures

Final: the run ended by itself. Every figure here: x86_64, clang++ 19.1.7, C++17, clang level 19 from the database, libstdc++ 14.2.0-19, closed world, engine (`--judged-control`), destination full, 104 units, 318 owned files, 861 owned movers. Tool: Slip `1da25103cf073b176a30f42c2182425f2f258667` (main `9fa1c57c2c78` with pull requests 518, 520 and 522), front end `67e0dfad13bc271bf6a61fa66d3ef76cde30a7f9`, `SLIP_TRIAL_REACH_HOLDS=1` and `SLIP_TRIAL_FRIEND_LINES=1`, `SLIP_TRIAL_ROWS` and `SLIP_TRIAL_ENGINE` unset. One hand change of the sources: `header.diff`. "Main's run" is the earlier full run of main `86c209a1ad37` (front end `3c6aabacdcc8`, reach switch only; branch `wip/850-standin-main`).

**In short.** Nothing is published. For the plans 4 to 11 a new error keeps 73 of 104 readers from parsing: a class that stays has its friend line written as `friend class ::llvm::ASTReader;`, and no such class is declared there. Then the tool holds 733 entities at once, 97 readers are accepted, and the last 7 are refused for the paired using-directive alone. No hold can cure that, so the run ends `rejected`. That is the cost that pull request 522 names; here it costs the whole result.

## Published

| | this run | main's run |
|---|---|---|
| published | **no** | yes |
| stop reason, the tool's words | `rejected`; plan `incomplete`; judged control `rejected`, `forward_stop` `nothing_to_propose`; exit code 0 | `refusal_free` |
| moved of owned movers | **0 of 861** | 55 of 861 |
| planned to move in the last plan, not published | 59 (`would-move.tsv`; 47 of them are among main's 55) | |
| changed files | 0 | 16 |
| plans / judgments | 13 / 22 | 7 / 14 |
| wall time | 1:22:33 | 55:12 |
| CPU seconds | 36,107 (user 35,096 + system 1,011) | 24,285 |
| largest process | 1,309,068 KB | 1,313,740 KB |
| workers | 8 job slots, no `-j` | 8 job slots, no `-j` |

The first line of the log: `migrate run: 1 round(s) (rejected), plan incomplete, 0 changed file(s), ... 0 movers, 861 stayers, ... 0.0% moved`. The 40 judgments and 12 rounds allowed were not used up.

`BasicTests` before the migration, with `header.diff`: 84 listed, 81 passed, 0 failed, 3 skipped. There is no rebuilt result to test: nothing is published.

The two runs differ in five things (three pull requests, one switch, the front end), so no difference here is that of one change.

## Judgments

Accepted = `verified` + accepted by outcome, counted positively. No judgment has an `unverified` reader.

| judgment | plan | accepted of 104 (verified + by outcome) | rejected | not parsed |
|---|---|---|---|---|
| 1 | 1 | 21 (4 + 17) | 40 | 43 |
| 2 | 2 | 21 (4 + 17) | 82 | 1 |
| 3 | 3 | 21 (4 + 17) | 33 | 50 |
| 4 | 3 | 21 (4 + 17) | 33 | 50 |
| 5 | 4 | 19 (3 + 16) | 9 | 76 |
| 6 | 4 | 21 (4 + 17) | 9 | 74 |
| 7 | 5 | 19 (3 + 16) | 9 | 76 |
| 8 | 5 | 21 (4 + 17) | 9 | 74 |
| 9 | 6 | 19 (3 + 16) | 8 | 77 |
| 10 | 6 | 21 (4 + 17) | 8 | 75 |
| 11 | 7 | 19 (3 + 16) | 8 | 77 |
| 12 | 7 | 21 (4 + 17) | 8 | 75 |
| 13 | 8 | 19 (3 + 16) | 9 | 76 |
| 14 | 8 | 21 (4 + 17) | 9 | 74 |
| 15 | 9 | 19 (3 + 16) | 9 | 76 |
| 16 | 9 | 21 (4 + 17) | 9 | 74 |
| 17 | 10 | 19 (3 + 16) | 9 | 76 |
| 18 | 10 | 21 (4 + 17) | 9 | 74 |
| 19 | 11 | 19 (3 + 16) | 9 | 76 |
| 20 | 11 | 21 (4 + 17) | 9 | 74 |
| 21 | 12 | 97 (4 + 93) | 6 | 1 |
| 22 | 13 | 97 (4 + 93) | 6 | 1 |

| plan | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| newly held | 0 | 3 | 2 | 35 | 7 | 4 | 7 | 2 | 3 | 1 | 2 | 733 | 3 |
| stays | 0 | 3 | 5 | 46 | 53 | 57 | 64 | 66 | 69 | 70 | 72 | 863 | 866 |

"Newly held" is the tool's own list (802 in all). Stays are the lines of the store's `stay-explain` file, without its `adl_reach_lost` lines, which hold nothing, and at plan 13 without the 59 lines `abandoned` of the entities that were to move. From plan 4 on they include ties; at plans 12 and 13 these are 64 entities outside the 861. Most accepted: judgments 21 and 22, 97 each. Their images have the same text; plan 13 only adds three holds of reason `split`.

## The last judgment

Seven readers are not accepted. **In each of them the added directive is what refuses.** Six have no other edit in their own file; `SourceManager.cpp` has one more (`using namespace SrcMgr;` became `using namespace ::clang::SrcMgr;`), and so far as the rows go it plays no part.

The first one in the log is `src/clang/unittests/Basic/SourceManagerTest.cpp`; it does not parse, so it has errors and no rows that could be waived. All four:

| line | error |
|---|---|
| 57:19, the member `std::shared_ptr<TargetOptions> TargetOpts` | `reference to 'TargetOptions' is ambiguous` |
| 46, `new TargetOptions` | the same |
| 47 | `no member named 'Triple' in 'element_type' (aka 'llvm::TargetOptions')` |
| 48 | `no viable conversion from 'shared_ptr<llvm::TargetOptions>' to 'const shared_ptr<clang::TargetOptions>'` |

The first reader that parses and is rejected is `src/clang/lib/Lex/Lexer.cpp`, with one row that is not waived: `changed`, `Lexer.cpp:287:14`, `DeclRefExpr`, in `StringifyImpl(T &, char)`.

**Does the image hold a line `using namespace ::llvm;` on which an unqualified call became ambiguous?** The line is in all seven: `using namespace clang; namespace llvm { } using namespace ::llvm;`. No **call** became ambiguous. Three other things happened:

| what | readers | places |
|---|---|---|
| a class name became ambiguous (error) | 1 | `TargetOptions`, `SourceManagerTest.cpp` |
| a call silently took another function: the `ImplicitCastExpr` of the argument is gone and the referenced function differs | 3 | `isDigit`, `PPDirectives.cpp:1445`, `Diagnostic.cpp:595`; `isHexDigit`, `LiteralSupport.cpp:197`, `:473` |
| functions of `llvm` joined the lookup of an operator on dependent operands, none left | 4 | `Lexer.cpp:287` (218 joined), `Module.cpp:224` (44), `Diagnostic.cpp:576`, `SourceManager.cpp:1219` |

`Diagnostic.cpp` has two of them. The second kind is a real change of the program's meaning and the refusal is right: `clang` has `isDigit(unsigned char)`, `llvm` has `isDigit(char)`, the argument is a `char`.

**Why no hold cures it.** The last plan writes the pair in 87 files (`pairs-plan-13.tsv`). In 85 of them, the seven included, it is written for the same eight movers: `CudaNameVersionMap`, `RISCV::RVVTypeCache`, `RISCV::operator^`, `RISCV::operator|`, `TypeTrait`, `getBinOpPrecedence`, `getTraitSpelling(ExpressionTrait)`, `noteBottomOfStack`. After plan 12, which holds what the refusing readers read, the tool finds nothing more to propose, and the pair is still written. In main's run the last plan retargeted two directives and paired none.

## The reach rule

It held **7 units** (`stayer_census.pinned_by_class.reach`), as many as in main's run, but not the same: six at plan 5 through `SourceLocation` (`==`, `!=`, `<`, `<=`, `>`, `>=`) and `scanSourceForDependencyDirectives` at plan 6. `==` is new. The run's lines: `found only through what stays: 6 stay, 2 fold(s)` (plan 5), `1 stay, 2 fold(s)` (plan 6), `0 stay` for every other plan.

## The using-directives

Sums over the 104 plan shards (`m4.rq.udir.*`), and lines counted in the text of the first image:

| | plan 1 | plan 2 | plan 13 |
|---|---|---|---|
| retargeted | 121 | 72 | 2 |
| paired | 0 | 49 | 87 |
| kept (`kept_rooted`) | 0 | 0 | 3 |
| decided / `unwritable` | 364 / 243 | 364 / 243 | 89 / 0 |

In the first plan no directive is kept as written: all 121 lines that name `clang` or a namespace in it are retargeted, and the text of image 1 has the same 121. With nothing held, nothing is paired. `unwritable` is the tool's counter; 364 is 121 + 243, and which sightings the 243 are was not looked at.

## Memory

One sample a minute (`run/memory.tsv`), 8 job slots. **Tool and workers together: at most 5.41 GB, at 15:44:56Z**, 14 minutes after the start. The whole container at the same time: 12.88 GB with file cache, which is its limit, and 5.22 GB without. Largest worker 1.26 GB (15:46:56Z), coordinating process 1.15 GB (16:33:09Z). Nothing was killed. The machine outside the container was not measured, and a sample can miss a short peak.

## Rejected rows

`rejected-rows.tsv`: judgments 21 and 22 (most accepted, and last), also 2 and 20. At 22 there are only nine groups:

| place | kind | readers here |
|---|---|---|
| `llvm/Support/raw_ostream.h:426` | derived_indeterminate substitution | 2 |
| `src/clang/lib/Basic/Diagnostic.cpp:576` | changed IntegerLiteral | 1 |
| `src/clang/lib/Basic/Diagnostic.cpp:595` | changed ImplicitCastExpr | 1 |
| `src/clang/lib/Basic/Module.cpp:224` | changed DeclRefExpr | 1 |
| `src/clang/lib/Basic/SourceManager.cpp:1219` | changed IntegerLiteral | 1 |
| `src/clang/lib/Lex/Lexer.cpp:287` | changed DeclRefExpr | 1 |
| `src/clang/lib/Lex/LiteralSupport.cpp:197` | changed ImplicitCastExpr | 1 |
| `src/clang/lib/Lex/LiteralSupport.cpp:473` | changed ImplicitCastExpr | 1 |
| `src/clang/lib/Lex/PPDirectives.cpp:1445` | changed ImplicitCastExpr | 1 |

The 20 largest groups of judgment 2 (82 rejected readers, 306 groups), beside judgment 2 of main's run, whose plan is another one:

| place | kind | readers here | readers, reference |
|---|---|---|---|
| `llvm/Support/raw_ostream.h:427` | changed DeclRefExpr | 64 | 26 |
| `llvm/Support/raw_ostream.h:789` | changed DeclRefExpr | 64 | 26 |
| `llvm/Support/Error.h:1289` | changed DeclRefExpr | 59 | 19 |
| `llvm/ADT/DenseMap.h:1070` | changed DeclRefExpr | 56 | 32 |
| `llvm/ADT/DenseMap.h:1151` | changed CXXThisExpr | 56 | 32 |
| `llvm/ADT/DenseMap.h:1303` | changed DeclRefExpr | 56 | 32 |
| `llvm/ADT/DenseMap.h:311` | changed DeclRefExpr | 56 | 32 |
| `llvm/ADT/DenseMap.h:392` | changed CXXThisExpr | 56 | 32 |
| `llvm/ADT/DenseMap.h:511` | changed CXXThisExpr | 56 | 32 |
| `llvm/ADT/DenseMap.h:521` | changed CXXThisExpr | 56 | 32 |
| `llvm/ADT/DenseMap.h:731` | changed DeclRefExpr | 56 | 32 |
| `llvm/ADT/DenseMap.h:751` | changed DeclRefExpr | 56 | 32 |
| `llvm/ADT/PointerIntPair.h:0` | removed  | 54 | 32 |
| `llvm/ADT/PointerIntPair.h:148` | changed DeclRefExpr | 54 | 32 |
| `llvm/ADT/PointerIntPair.h:152` | changed DeclRefExpr | 54 | 32 |
| `llvm/ADT/PointerIntPair.h:155` | changed DeclRefExpr | 54 | 32 |
| `llvm/ADT/PointerIntPair.h:156` | changed DeclRefExpr | 54 | 32 |
| `llvm/ADT/PointerIntPair.h:159` | changed DeclRefExpr | 54 | 32 |
| `llvm/ADT/PointerIntPair.h:163` | changed DeclRefExpr | 54 | 32 |
| `llvm/ADT/PointerIntPair.h:167` | changed declarations | 54 | 32 |

For 20 of the 82 readers of judgment 2, and 2 of the 6 of judgments 21 and 22, the placed rows do not add up to the tool's own count of keys.

`lookups-judgment-2.tsv`, `-20.tsv`, `-22.tsv` compare one reader for each of the largest `DeclRefExpr` places. In every one functions joined the lookup set, none left, and all other fields are equal.

## Files

- `top-causes.md`: the five causes that hold or refuse the most.
- `holds-by-cause.tsv` (all plans, by cause text, then by reason), `holds-by-plan.tsv`, `holds-entities.tsv`; `not-parsed.tsv`, `judgments.tsv`, `rejected-rows.tsv`, `lookups-judgment-*.tsv`, `pairs-plan-13.tsv`, `would-move.tsv`, `progress.md`.
- `run/`: `migrate.log`, `summary-cut.json` (long lists cut and marked), `memory.tsv`. No patch: the run's is empty. `scripts/`: how each file was made.
