small cases at main 2ea829b1e308, GCC 13.3.0, glibc 2.41: run 136 of 141; GONE 19 (one of them, p39b, only because of this glibc), SAME (still failing) 29, SAME (published as before) 46, SAME (nothing to publish, as before) 2, CHANGED 4, NEW FAILURE 0, WRONG IMAGE 0, no expected row 36 (29 publish, 6 fail, 1 nothing to publish), NOT RUN 5 (no Boost); by cause: B1 part (p43e and p43f need 1 judgment now, the others still 2), B2 left (p45; p39b with an older glibc's weak references), B3 gone (p46f fails for another cause), B4 left, B5 left, B6 left, B7 left, B8 left, B9 left, B10 left, B11 left, B12 left, B14 gone, B15 left, B16 left, B17 gone, B18 part (the split alias is gone, B9's gap is left), B19 left, B20 gone; B3 main shape (p46) gone; B14 (p35) gone

machine: AMD EPYC 9555P 64-Core Processor, 8 CPUs; first build 4.8 minutes; all cases 1.4 minutes wall, 4 at a time

## How it was run

- Tool: `slip 0.0.0 (kiln 1.4.0+546ef857e)`, release build of main `2ea829b1e3081a768de70c2edb5afc0659022fd2`. Compiler: g++ 13.3.0 with libstdc++ 13 (v0.15's table was made with 13.3.1).
- Flags: `UPFRONT=1 DIGEST=1 STD=gnu++23`. `p38`, `p38b`, `p38c`, `p40`, `p40b` at `STD=c++17`. `p38b` with `-DNDEBUG`. `p45g`, `p43e`, and also `p43f` and `p43g` (derived from `p43e`), with `-D_GLIBCXX_GTHREAD_USE_WEAK=0`. No run used the compiler comparison.
- Judgments: the count in the log's `judged control:` line. Moved: the log's `moved n/m` line; it is absent when nothing is published.
- First item: the first item of `out/rounds/conflicts.txt`; names in it are written '…'. Step line: the kinds of line that item proposes; every `stay` line is marked as a workaround by the tool.
- SAME for a failure means that the expected item is in the list, by its id (`p76`: by its finding).
- Every one of the 94 published patches was applied to a copy, and `g++ -fsyntax-only` accepts every unit. Further, 93 of the 94 link and run with the same exit code and output before and after; `p41b` does not link even before the patch.
- NOT RUN for want of Boost: `p33`, `p33b`, `p33c`, `p59`, `p59b`.
- Notes name a function where a search found it. Nothing in the product code was run or changed to confirm it.

## B3: unnamed namespace stays

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p46` | 0 | 11 | 1/1 | 1 | none | - | digest_unknown, StayInUnnamedNamespace | GONE |
| `p46b` | 0 | 11 | 1/1 | 1 | none | - | digest_unknown, StayInUnnamedNamespace | GONE |
| `p46c` | 0 | 11 | 1/1 | 1 | none | - | published | SAME |
| `p46d` | 0 | 11 | 1/1 | 1 | none | - | published | SAME |
| `p46e` | 0 | 10 | 1/3 | 1 | none | - | digest_unknown, StayInUnnamedNamespace | GONE |
| `p46f` | 1 | 0 | - | 1 | `e5ee6be4b827836d` gap spelling (sema_undeclared_var_use): use of undeclared identifier '…' | y: stay | undeclared identifier in the image | SAME |
| `p48l` | 0 | 8 | 1/1 | 1 | none | - | digest_unknown, StayInUnnamedNamespace | GONE |
| `p41c` | 1 | 0 | - | 1 | `bf99dee529f775ae` gap spelling (opening_not_written): unkeyed_unit | y: stay | StayInUnnamedNamespace and opening_not_written | CHANGED (the B3 item is gone, the B9 gap is left) |

Notes.
- The four cases of the shape (`p46`, `p46b`, `p46e`, `p48l`) publish. `p46e` moves 1 of 3: the other two stay by rule `S1g:unwritable_opening`.
- `p46f`, at `ro/topic.h:6`, used at `src/a.cpp:4`: not this cause. The use in the function is a site with reason `macro_body` and no candidate; the opening around the read-only macro's call was split. Same as `p48b` (B11).
- The refusal `StayInUnnamedNamespace` still exists where OWNED text inside an unnamed namespace stays: six cases under `other`. It comes from `add_stay`, `kiln/crates/kiln_sema/src/bmi_ast/inst/identity/movement.rs:229`.

## B14: relative name through an object-like macro

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p35` | 0 | 15 | 2/2 | 1 | none | - | undeclared identifier in the image | GONE |
| `p35b` | 0 | 14 | 2/2 | 1 | none | - | (no row) | NO ROW |

## B9: function through a using-directive holds the opening

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p41` | 1 | 0 | - | 1 | `bf99dee529f775ae` gap spelling (opening_not_written): unkeyed_unit | y: stay | opening_not_written, unkeyed_unit | SAME |
| `p41b` | 0 | 21 | 1/1 | 1 | none | - | published | SAME |

Notes.
- Place: `src/a.cpp:5`, the reopened namespace. Reader accepted; the opening is not written.
- List: `unkeyed_unit`, step `whole_opening`; hold `unwritten_opening:unkeyed_unit`. A unit in the opening has no key.
- Reason given in `fold_from_summary`, `crates/slip_reduce/src/fold.rs:3072`.

## B10: owned macro writes a directive

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p47` | 1 | 0 | - | 1 | `e31e8aca53f7676a` gap spelling (opening_not_written): macro_body [+1 more] | y: stay | two gaps opening_not_written, macro_body | SAME |
| `p47b` | 0 | 0 | 0/8 | 1 | none, nothing to publish | - | exit 0, nothing to publish | SAME |
| `p47c` | 1 | 0 | - | 1 | `5dea3ab25d11ecbd` gap spelling (sema_unknown_typename): unknown type name '…' [+2 more] | y: stay | macro_body gaps and unknown type | SAME |
| `p47d` | 0 | 26 | 8/8 | 1 | none | - | published | SAME |
| `p47e` | 0 | 19 | 1/9 | 1 | none | - | digest_unknown, StayInUnnamedNamespace | GONE |
| `p47f` | 1 | 0 | - | 1 | `e31e8aca53f7676a` gap spelling (opening_not_written): macro_body [+1 more] | y: stay | StayInUnnamedNamespace and two macro_body gaps | CHANGED (the B3 item is gone, the two B10 gaps are left) |
| `p30` | 0 | 0 | 0/4 | 1 | none, nothing to publish | - | exit 0, nothing to publish | SAME |

Notes.
- Place: `src/mapping.h:1` and `:2` (`p47`, `p47c`, `p47f`), the two calls of the owned macro. List: `macro_body`, step `whole_opening`; hold `unwritten_opening:macro_body`.
- The surrounding opening at `src/a.cpp:4` is a site with reason `stay_not_honoured` in `p47`.
- `p47c`: also the image fails at `src/a.cpp:14`; that name is a site with reason `unnamed_view` and no candidate.
- `p47e` publishes, moving 1 of 9 (5 stay by policy, 3 by `stay_not_honoured`). `p47b` and `p30` end with nothing to publish, as before.
- The fold's `macro_body` is given in `fold_from_summary`, `crates/slip_reduce/src/fold.rs:2781`, `:2841` and `:2927`; which of them applies here was not traced.

## B11: read-only macro, mixed expansion

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p48` | 1 | 0 | - | 1 | `ea2618f4702cb1e3` gap spelling (opening_not_written): stay_not_honoured | y: stay | opening_not_written, stay_not_honoured | SAME |
| `p48b` | 1 | 0 | - | 1 | `41325cebcfc17cc7` gap spelling (sema_undeclared_var_use): use of undeclared identifier '…' | y: stay | undeclared identifier in the image | SAME |
| `p48c` | 0 | 24 | 3/3 | 1 | none | - | published | SAME |
| `p48d` | 1 | 0 | - | 1 | `be522a181babab4c` gap spelling (sema_undeclared_var_use): use of undeclared identifier '…' | n | undeclared identifier in the image | SAME |
| `p48e` | 0 | 24 | 3/3 | 1 | none | - | published | SAME |
| `p48f` | 0 | 25 | 4/4 | 1 | none | - | published | SAME |
| `p48g` | 0 | 25 | 5/5 | 1 | none | - | published | SAME |
| `p48j` | 1 | 0 | - | 1 | `ea2618f4702cb1e3` gap spelling (opening_not_written): stay_not_honoured | y: stay | StayInUnnamedNamespace and stay_not_honoured gap | CHANGED (the B3 item is gone, the B11 gap is left) |
| `p48k` | 0 | 19 | 1/3 | 1 | none | - | digest_unknown, StayInUnnamedNamespace | GONE |

Notes.
- `p48`, `p48j`: `src/a.cpp:4`, the owned opening. List: `stay_not_honoured`, step `whole_opening`; hold `unwritten_opening:stay_not_honoured`.
- That reason is given in `fold_from_summary`, `crates/slip_reduce/src/fold.rs:3189`, or in `plan_blocks`, `crates/slip_refactor/src/relocate/blocks.rs:1128`; which one was not traced.
- `p48b`, `p48d`: `ro/topic.h:6` and `:7`, used at `src/a.cpp:8`. The opening is split around the macro's call (two empty insertions at `src/a.cpp:6`) and the use is a site with reason `macro_body`, no candidate.
- `p48k` publishes, moving 1 of 3 (1 by policy, 1 by `stay_not_honoured`).

## B12: declared-only C function

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p48h` | 1 | 0 | - | 1 | `a08bd344d6a3e8ec` gap spelling (opening_not_written): stay_not_honoured | y: stay | opening_not_written, stay_not_honoured | SAME |
| `p48i` | 1 | 0 | - | 1 | `a08bd344d6a3e8ec` gap spelling (opening_not_written): stay_not_honoured | y: stay | opening_not_written, stay_not_honoured | SAME |

Notes.
- Place: `src/dg.h:2`, the opening that holds the C-linkage block. List: `stay_not_honoured`, step `whole_opening`; hold `unwritten_opening:stay_not_honoured`.
- One declaration of the block stays by rule `S2:declared_only`, in `p48h` too, where the other one is defined.
- `p48h`: the definition at `src/a.cpp:2` is a site with reason `declarator_placement_unknown`, 2 candidates.
- Reason given as under B11.

## B15: name at the start of a continuation line

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p57` | 1 | 0 | - | 1 | `c1a3d977372f2a32` gap spelling (sema_undeclared_var_use): use of undeclared identifier '…' | n | undeclared identifier in the image | SAME |
| `p57b` | 0 | 16 | 1/1 | 1 | none | - | published | SAME |
| `p57c` | 1 | 0 | - | 1 | `00d556a2cd620aa7` gap spelling (sema_undeclared_var_use): use of undeclared identifier '…' | n | undeclared identifier in the image | SAME |
| `p57d` | 0 | 14 | 1/1 | 1 | none | - | published | SAME |
| `p57e` | 0 | 14 | 1/1 | 1 | none | - | published | SAME |
| `p57f` | 0 | 15 | 1/1 | 1 | none | - | published | SAME |
| `p57g` | 0 | 15 | 1/1 | 1 | none | - | published | SAME |
| `p47g` | 1 | 0 | - | 1 | `41bc9e3d281748fe` gap spelling (sema_undeclared_var_use): use of undeclared identifier '…' | y: stay | undeclared identifier in the image | SAME |

Notes.
- `p57`: `src/dbg.h:10`, reported on the backslash before the name. `p57c`: `src/dbg.h:10`. `p47g`: `src/base.h:5`.
- In all three the name at column 1 of the continuation line has NO site in the list. In `p57` the other use, one line above and not at column 1, has one (`proposed`, 1 candidate).
- What the list has is the macro's use (`src/a.cpp:2`; `src/a.cpp:4` in `p47g`), reason `macro_body`, no candidate.
- The controls with the name off column 1 (`p57d` to `p57g`) publish.

## B16: macro head split between body and argument

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p52` | 1 | 0 | - | 2 | `aaa68da1ca54bd4f` gap spelling (sema_no_member): no member named '…' in namespace '…' [+2 more] | y: stay | no member in namespace, 2 judgments | SAME |
| `p52b` | 0 | 21 | 2/3 | 1 | none | - | published | SAME |
| `p52c` | 1 | 0 | - | 2 | `932427f00ce66401` gap spelling (sema_no_member): no member named '…' in namespace '…' [+2 more] | y: stay | no member in namespace, 2 judgments | SAME |

Notes.
- `p52`: `src/traits.h:9`; `p52c`: `src/traits.h:8`, used at `src/mapping.h:1`.
- List: the macro's call is a site with reason `crossing`, no candidate. The two further items of each case follow from the first.
- `crossing` is given in `write_claims_declining`, `crates/slip_refactor/src/relocate/requalify/claims.rs:691`, or in `plan_blocks`, `crates/slip_refactor/src/relocate/blocks.rs:1195` and `:1260`; which one was not traced.

## B17: alias target

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p50` | 0 | 19 | 1/1 | 1 | none | - | undeclared identifier at the target | GONE |
| `p50b` | 0 | 15 | 1/1 | 1 | none | - | undeclared identifier at the target | GONE |
| `p50c` | 0 | 15 | 2/2 | 1 | none | - | undeclared identifier at the target | GONE |
| `p36h` | 0 | 19 | 2/2 | 1 | none | - | expected namespace name | GONE |

## B18: split namespace

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p43e` | 0 | 21 | 1/2 | 1 | none | - | published, 2 judgments | SAME (1 judgment, was 2) |
| `p43f` | 1 | 0 | - | 1 | `b20e3224139298a1` gap spelling (opening_not_written): unkeyed_unit | y: stay | opening_not_written, unkeyed_unit, 2 judgments | SAME (1 judgment, was 2) |
| `p43g` | 1 | 0 | - | 1 | `b20e3224139298a1` gap spelling (opening_not_written): unkeyed_unit | y: stay | no member; also opening_not_written | CHANGED (the image is accepted now, the B9 gap is left) |

Notes.
- The second half of the cause (`p43g`: no member in the namespace, at the alias) is gone: both readers are accepted.
- What is left is `src/b.cpp:4`, `unkeyed_unit`, `whole_opening`: the same reason as B9.
- `p43f` and `p43g` with weak references forced on (see B2): the same item.

## B1: a second judgment is needed

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p42` | 0 | 20 | 1/1 | 2 | none | - | published, 2 judgments | SAME |
| `p44` | 0 | 13 | 1/1 | 2 | none | - | published, 2 judgments | SAME |
| `p51` | 0 | 20 | 1/2 | 2 | none | - | published, 2 judgments | SAME |
| `p51b` | 0 | 11 | 0/2 | 2 | none | - | published, 2 judgments | SAME (0 of 2 move; the patch only respells a directive) |
| `p58` | 0 | 23 | 1/2 | 2 | none | - | published, 2 judgments | SAME |

Notes. All five publish as before and still need 2 judgments. Of the cases that needed 2, `p43e` and `p43f` (under B18) now need 1; `p58b` (OPEN) still needs 2.

## B20: dependent plain call

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p53` | 0 | 11 | 1/1 | 2 | none | - | undeclared identifier, 2 judgments | GONE |
| `p53b` | 0 | 11 | 1/1 | 1 | none | - | published | SAME |
| `p37` | 0 | 12 | 1/1 | 2 | none | - | undeclared identifier, 2 judgments | GONE |
| `p37c` | 0 | 16 | 1/1 | 1 | none | - | published | SAME |

## B19: block-scope directive and alias

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p43` | 1 | 0 | - | 1 | `f892a1ff4df200b9` gap spelling (parse_expected_namespace_name): expected namespace name | n | expected namespace name | SAME |
| `p43b` | 0 | 18 | 1/1 | 1 | none | - | published | SAME |
| `p43c` | 0 | 19 | 1/2 | 1 | none | - | published | SAME |

Notes.
- Place: `src/a.cpp:4`, the directive at block scope. It has NO site in the list. The alias at `src/a.cpp:6` has one (`proposed`, 1 candidate).
- Everything in the old root moves in this case, so the directive names a namespace that no longer exists. The controls, where something stays in the old root, publish.

## B2: weak reference

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p45` | 1 | 0 | - | 1 | `a5fa8cdabff3bf08` gap proof (digest_unknown): 1 live row(s) are not equal, first declared '…' unknown: source: SymbolNameString | n | digest_unknown, weak reference row | SAME |
| `p45b` | 0 | 13 | 2/2 | 1 | none | - | published | SAME |
| `p45c` | 0 | 13 | 2/2 | 1 | none | - | published | SAME |
| `p45d` | 0 | 12 | 2/2 | 1 | none | - | published | SAME |
| `p45e` | 0 | 13 | 2/2 | 1 | none | - | published | SAME |
| `p45f` | 0 | 13 | 2/2 | 1 | none | - | published | SAME |
| `p45g` | 0 | 11 | 1/1 | 1 | none | - | published | SAME |
| `p39` | 0 | 11 | 1/1 | 1 | none | - | digest_unknown, weak reference row | GONE (see the notes) |
| `p39b` | 0 | 11 | 1/1 | 1 | none | - | digest_unknown, weak reference row | GONE (only with this glibc: NOT a fix, see the notes) |
| `p39c` | 0 | 11 | 1/1 | 1 | none | - | published | SAME |

Notes.
- `p39`: no item at all here, so `__gthrw___pthread_key_create` is NOT in it. With this glibc libstdc++ writes no weak reference: `-D_GLIBCXX_GTHREAD_USE_WEAK=1` changes nothing, because `bits/os_defines.h` sets it back to 0.
- Extra run, not in the table: the same cases with a copy of `bits/os_defines.h` in front whose glibc test is off, so that the weak references are written as with a glibc older than 2.34. The compiler's preprocessed output shows them. It stands in for an older glibc; no such host was used.
- In that run `p39b` FAILS: `1884b949a7c7a072` gap proof (digest_unknown), `__gthrw___pthread_key_create`, `SymbolNameString`, at `gthr-default.h:237`. `p39`, `p39c`, `p70b`, `p70c`, `p71b` and `p72d` publish, and their patched sources compile.
- So the cause is LEFT for a host with an older glibc, and `p39b`'s GONE in the table must not be read as a fix. `p45` shows it on every host.
- Reason given in `check_symbol_text`, `kiln/crates/kiln_sema/src/outcome/names.rs:90`, or in `symbol_name`, `masks.rs:600` beside it; which one was not traced.

## B4: index sequence in a signature

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p73` | 1 | 0 | - | 1 | `ae3617bb2f0718c4` gap proof (digest_unknown): 3 live row(s) are not equal, first function '…' unknown: source: RefersToUnkeyable(Unsupported) | n | digest_unknown, RefersToUnkeyable(Unsupported) | SAME |
| `p73b` | 0 | 13 | 2/2 | 1 | none | - | published | SAME |
| `p73c` | 1 | 0 | - | 1 | `cf4d6661da6618bc` gap proof (digest_unknown): 3 live row(s) are not equal, first function '…' unknown: source: RefersToUnkeyable(Unsupported) | n | digest_unknown, RefersToUnkeyable(Unsupported) | SAME |
| `p73d` | 0 | 13 | 2/2 | 1 | none | - | published | SAME |
| `p73e` | 1 | 0 | - | 1 | `e0621d5163c7980e` gap proof (digest_unknown): 3 live row(s) are not equal, first function '…' unknown: source: RefersToUnkeyable(Unsupported) | n | digest_unknown, RefersToUnkeyable(Unsupported) | SAME |

## B5: asm statement

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p75` | 1 | 0 | - | 1 | `7dde2d1ddd0f112e` gap proof (digest_different): 1 live row(s) are not equal, first function '…' equal in core but for position; the records accept this reader | y: stay | digest_different, position only | SAME |
| `p75b` | 1 | 0 | - | 1 | `4b6a857c05381e12` gap proof (digest_different): 1 live row(s) are not equal, first function '…' equal in core but for position; the records accept this reader | y: stay | digest_different, position only | SAME |
| `p75c` | 1 | 0 | - | 1 | `4fbd66ee2b3ed244` gap proof (digest_different): 1 live row(s) are not equal, first function '…' equal in core but for position; the records accept this reader | y: stay | digest_different, position only | SAME |

## B6: unnamed class

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p74` | 1 | 0 | - | 1 | `34cac0775c8166e7` gap proof (digest_unknown): 3 live row(s) are not equal, first function '…' unknown: source: RefersToUnkeyable(UnnamedClass) | y: stay | digest_unknown, RefersToUnkeyable(UnnamedClass) | SAME |
| `p74b` | 1 | 0 | - | 1 | `c19b8785be73742d` gap proof (digest_unknown): 3 live row(s) are not equal, first function '…' unknown: source: RefersToUnkeyable(UnnamedClass) | y: stay | digest_unknown, RefersToUnkeyable(UnnamedClass) | SAME |

## B7: retained specialization

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p76` | 1 | 0 | - | 1 | `c164d7799eebd89d` gap proof (digest_unknown): source: the front end refuses the move of the plan: InvalidRetainedSpecialization: '…' | n | digest_unknown, InvalidRetainedSpecialization | SAME (same finding, new id) |
| `p76b` | 0 | 12 | 1/1 | 1 | none | - | published | SAME |

## B8: stringized name in a template argument

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p72` | 1 | 0 | - | 1 | `929931c74050c53f` gap proof (Changed): Changed: '…' | y: stay | Changed | SAME |
| `p72b` | 0 | 14 | 1/2 | 1 | none | - | published | SAME |
| `p72c` | 0 | 15 | 2/2 | 1 | none | - | published | SAME |
| `p72d` | 0 | 15 | 2/2 | 1 | none | - | digest_unknown, weak reference row | GONE |

## OPEN

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p49` | 0 | 34 | 2/3 | 1 | none | - | published | SAME |
| `p49b` | 0 | 37 | 2/3 | 1 | none | - | published | SAME |
| `p54` | 0 | 23 | 2/2 | 1 | none | - | published | SAME |
| `p56` | 0 | 16 | 1/1 | 1 | none | - | published | SAME |
| `p58b` | 0 | 21 | 1/1 | 2 | none | - | published, 2 judgments | SAME |
| `p59` | - | - | - | - | no Boost | - | published | NOT RUN (no Boost) |
| `p59b` | - | - | - | - | no Boost | - | published | NOT RUN (no Boost) |

## LIST

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p70` | 0 | 15 | 1/1 | 1 | none | - | published | SAME |
| `p70b` | 0 | 15 | 1/1 | 1 | none | - | Changed | GONE |
| `p70c` | 0 | 22 | 1/2 | 1 | none | - | digest_unknown, weak reference row | GONE |
| `p71` | 0 | 17 | 1/1 | 1 | none | - | published | SAME |
| `p71b` | 0 | 17 | 1/1 | 1 | none | - | Changed, Added, Removed | GONE |
| `p38` | 1 | 0 | - | 1 | `b4f69d79ed4925ca` conflict change/name_text (name_text): 1 row(s) of the reader differ by a name's text alone: '…' | y: stay, waive-class | conflict change/name_text | SAME |
| `p38b` | 0 | 15 | 1/1 | 1 | none | - | published | SAME |
| `p38c` | 1 | 0 | - | 1 | `312274a82fc75b74` conflict change/name_text (name_text): 1 row(s) of the reader differ by a name's text alone: '…'; the records accept this reader | y: stay, waive-class | conflict change/name_text | SAME |
| `p40` | 0 | 14 | 1/2 | 1 | none | - | published | SAME |
| `p40b` | 0 | 14 | 2/2 | 1 | none | - | published | SAME |

## other: no row in the expected table

| Case | Exit | Patch lines | Moved | Judgments | First item | Step line | v0.15 result | Verdict |
|---|---|---|---|---|---|---|---|---|
| `p30b` | 1 | 0 | - | 1 | `de910146866f4a29` gap proof (digest_unknown): source: the front end refuses the move of the plan: StayInUnnamedNamespace: '…' [+2 more] | n | (no row) | NO ROW |
| `p30c` | 0 | 0 | 0/4 | 1 | none, nothing to publish | - | (no row) | NO ROW |
| `p30d` | 1 | 0 | - | 1 | `a915caa9fa176f21` gap proof (digest_unknown): source: the front end refuses the move of the plan: StayInUnnamedNamespace: '…' | n | (no row) | NO ROW |
| `p30e` | 1 | 0 | - | 1 | `d7694c18e349d0b7` gap proof (digest_unknown): source: the front end refuses the move of the plan: StayInUnnamedNamespace: '…' | n | (no row) | NO ROW |
| `p30g` | 0 | 15 | 3/3 | 1 | none | - | (no row) | NO ROW |
| `p31` | 1 | 0 | - | 1 | `76b77c8e27ec866a` gap proof (digest_unknown): source: the front end refuses the move of the plan: StayInUnnamedNamespace: '…' | n | (no row) | NO ROW |
| `p31a` | 0 | 18 | 1/2 | 1 | none | - | (no row) | NO ROW |
| `p31c` | 1 | 0 | - | 1 | `b0c9dcb9e44c2ead` gap proof (digest_unknown): source: the front end refuses the move of the plan: StayInUnnamedNamespace: '…' | n | (no row) | NO ROW |
| `p31d` | 0 | 15 | 2/2 | 1 | none | - | (no row) | NO ROW |
| `p31e` | 1 | 0 | - | 1 | `6014588112d9334b` gap proof (digest_unknown): source: the front end refuses the move of the plan: StayInUnnamedNamespace: '…' | n | (no row) | NO ROW |
| `p31n` | 0 | 14 | 2/2 | 1 | none | - | (no row) | NO ROW |
| `p32` | 0 | 20 | 2/2 | 1 | none | - | (no row) | NO ROW |
| `p32b` | 0 | 20 | 2/2 | 1 | none | - | (no row) | NO ROW |
| `p32c` | 0 | 16 | 4/4 | 1 | none | - | (no row) | NO ROW |
| `p32d` | 0 | 20 | 2/2 | 1 | none | - | (no row) | NO ROW |
| `p33` | - | - | - | - | no Boost | - | (no row) | NOT RUN (no Boost) |
| `p33b` | - | - | - | - | no Boost | - | (no row) | NOT RUN (no Boost) |
| `p33c` | - | - | - | - | no Boost | - | (no row) | NOT RUN (no Boost) |
| `p34` | 0 | 14 | 1/1 | 1 | none | - | (no row) | NO ROW |
| `p34b` | 0 | 13 | 1/1 | 1 | none | - | (no row) | NO ROW |
| `p34c` | 0 | 14 | 1/1 | 1 | none | - | (no row) | NO ROW |
| `p34d` | 0 | 11 | 1/1 | 1 | none | - | (no row) | NO ROW |
| `p34e` | 0 | 11 | 1/1 | 1 | none | - | (no row) | NO ROW |
| `p34f` | 0 | 11 | 1/1 | 1 | none | - | (no row) | NO ROW |
| `p34g` | 0 | 11 | 1/1 | 1 | none | - | (no row) | NO ROW |
| `p36` | 0 | 14 | 1/1 | 2 | none | - | (no row) | NO ROW |
| `p36b` | 0 | 12 | 1/1 | 1 | none | - | (no row) | NO ROW |
| `p36c` | 0 | 16 | 2/2 | 1 | none | - | (no row) | NO ROW |
| `p36d` | 0 | 16 | 2/2 | 1 | none | - | (no row) | NO ROW |
| `p36e` | 0 | 15 | 1/1 | 2 | none | - | (no row) | NO ROW |
| `p36f` | 0 | 14 | 2/2 | 1 | none | - | (no row) | NO ROW |
| `p36g` | 0 | 20 | 1/1 | 2 | none | - | (no row) | NO ROW |
| `p36i` | 0 | 14 | 1/2 | 2 | none | - | (no row) | NO ROW |
| `p36j` | 0 | 14 | 1/1 | 2 | none | - | (no row) | NO ROW |
| `p36k` | 0 | 15 | 1/1 | 1 | none | - | (no row) | NO ROW |
| `p36l` | 0 | 13 | 1/1 | 2 | none | - | (no row) | NO ROW |
| `p36m` | 0 | 12 | 2/2 | 1 | none | - | (no row) | NO ROW |
| `p37b` | 0 | 12 | 1/1 | 1 | none | - | (no row) | NO ROW |

Notes.
- These cases have no row in the expected table, so they have no verdict. `p35b` (B14) has none either.
- `p30b`, `p30d`, `p30e`, `p31`, `p31c`, `p31e` fail with `StayInUnnamedNamespace` for an entity of an OWNED unnamed namespace: B3's refusal, in another shape than `p46`.
- `p30b`: also `src/list.h:2` and `:3`, `macro_body`, `whole_opening`, as B10.
- `p31`, `p31c`, `p31e`: the C function stays by rule `S2:declared_only`.
