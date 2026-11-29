# WP-178 fix round 2 + WP-177 follow-ups: re-check of PR #29 (head `e8cd8bed`)

I could not write `.build/review-178/c/findings.md` (the harness refuses report files from subagents), so the whole text is below. The probes, logs and mutation results are in `/Volumes/AgentWork/slip-helper/.build/review-178/c/`. The worktree is clean at the end (`git status --short` is empty). The private `SLIP_TEST_ROOT` and the PATH directory without clang under `/build/slip-helper/` are removed.

## Verdict
**There is no wrong oracle and no must-fix.** W-A, M-A, S-A..S-C, N-A..N-H and WP-177's SF-A, SF-B and N-1..N-5 are all closed. One should-fix and some notes remain. All of them are in harness tests or wording, none in a fixture oracle.

## Counts (question 3)
- **Cases:** 200 `migrate` cases (52 WP-177 + 148 WP-178).
- **Clang:** `clang++-19 -fsyntax-only -Wall -Wextra -pedantic` over every `pre/` and overlaid `post/` in every configuration: 363 compiles, **0 errors**. There is 1 warning, in `move-inline-reopening-refused` pre, which WP-177 intends.
- **Referents:** `zz_refs2` gives 149/149 SAME (every case with a `post/`, the new case included).
- **`cargo xtask transform --only migrate`:** 0 passed, 0 failed, 200 xfail; exit 0.
- **`--clang-lint --only migrate`:** 200 passed, 0 failed.
- **`cargo test -p xtask --test transform`:** 51 passed.

## Item status (questions 1 and 4)

**W-A `two-view`: closed.**
- `dep_val(d.v)` now takes an `int`, so there is no ADL and the lookup is `Unqualified`.
- In the moved `combine`, R2(b) fails, so R4 gives `legacy::sub::dep_val(d.v)`.
- `Dep` and `const Dep &` become `legacy::sub::Dep` by R4.
- In `a.cpp` and `b.cpp`, `legacy::sub::Dep` and `dep_val` stay by R2(a); `Mine` and `combine` are respelled to `acme::sub::…` by R3.
- M1 renames only the outer root. R5 adds nothing.
- Every edit in `post/` is 09's minimal edit, and there are no others. `zz_refs2` gives SAME (38 refs).

**M-A: closed.** Each naive edit now fails to compile, and each `post/` is clean at `-std=c++20`, the default (neither case has a `std:` line):
- **coroutine:** moving `operator co_await` fails with "no member named 'await_ready' in 'legacy::DepAwaitable'".
- **defaulted comparison:** moving `operator==` fails with "'GW' cannot be compared, 'operator==' implicitly deleted".

**Should-fixes and notes from the last review: closed.**
- **S-A:** the four S4 (a) `why.md` files now say the wrong edit is caught by bytes only.
- **S-B:** `operator new` is `noexcept`, and the case compiles with no warning.
- **S-C:** `why.md` names the residue tokens at 6:31 and 6:39; I checked both columns.
- **N-C:** the case is renamed to `operator-r6c-conversion-kept`.
- **N-D:** the new case `using-decl-u2-same-side-kept` is derived right: M6 moves the using-declaration with the block, U2's same-side clause keeps `helper()`, and its xfail is `M4-R4`.
- **N-E:** `new-root-already-used` now needs `M4-M1b, M4-R1b`, and `hazard-07` needs `M4-M1b, M4-R1a`.
- **N-G:** the missing `spec:` lines are added and `hazard-10` says `ok(...)`.
- **N-H:** reworded.
- **Q-4 and Q-6:** the fixtures match the rulings in `c9c9b043`.

**WP-177 SF-A: closed.**
- In `run.rs:594-612`, every line of `expect.txt` must appear in stdout, and every stdout `refuse(` line must be in `expect.txt`. Together that is set equality on refusals.
- `test_file.rs:785-808` requires at least one `refuse(` line when `state: refused`.
- A case with no `expect.txt` is an ERROR (`run.rs:955`), so nothing bypasses the check.
- `spec/harness.md` matches.
- Set equality means a fixture must now list every refused site. I read all 49 refusal cases: each has exactly one site that 09 refuses. All 49 anchors land on §11.2's first token.

**WP-177 SF-B: closed.**
- `s6_4_clang_lint` runs its compiler-free checks first, then reports a skip.
- With clang removed from PATH, the test passes with `SKIP`, fails under `SLIP_REQUIRE_ALL=1`, and the whole binary passes 51/51.

**WP-177 N-1, N-2/N-3 (mutants D, N7, N8) and N-5: closed.**

## Findings

### Should-fix
**S-1 A sweep test treats a template-id pin as normal syntax, against `c9c9b043`.**
- **Where:** `xtask/tests/transform.rs:4519-4532`, the `tmpl-refused-pin` case in `wp178_fr2_variant_template_instantiation`.
- **What:** its expected line is `refuse(dependent) inc/tmpl.h:4:12 pin legacy::Box<int>, legacy::eval(int)`. The comment says "template-id pin syntax accepted".
- **Why it matters:** 09 §11.2 pins a template bare, and a specialisation is never a unit, so this pin form is not normative. The anchor also points at line 4 of a one-line file.
- **Reproduction:** read the test. The harness never checks pin grammar, so the assertion only restates that leniency and records a wrong form as covered.
- **Fix:** use `pin legacy::Box, legacy::eval(int)` with a real anchor such as `inc/tmpl.h:1:58` (`eval`), and reword the comment. Or drop the case.

### Notes
- **N-1 How much the sweep tests add (question 5).** `wp178_fr2_variant_both_orders` has real teeth: it is the only test that kills my mutant X1. The five C++-shape tests mostly restate s6_4: a clang error makes the test fail. Their genuinely new checks are:
  - the default read-only `dep` directory;
  - TU discovery under `src/`;
  - a `cdb.json` whose `directory` is a subdirectory;
  - nested paths in the "post-image not compiled" message;
  - every `cdb.json` entry compiled, in both orders.
- **N-2 A 09 imprecision, for its author.** 09 R6c says "these lookups are ADL-only". That is not true for a defaulted comparison's member `==` or for `operator co_await`, which also use ordinary unqualified lookup. That is why M-A's naive edits compiled in fix round 1. The effect is only over-refusal, which fails closed.
- **N-3** Two `why.md` files name a wrong edit that only bytes catch, without saying so (unchanged since fix round 1): `directive-none-moves-untouched/why.md:6` and `alias-u3-none-reached-stayer-view/why.md:7`.
- **N-4** `adl-greedy-in-home-refused/why.md` has no explicit wrong-edit sentence (unchanged this round).
- **N-5** The skip logic exists twice: inline in `s6_4_clang_lint` and as `require_clang_or_skip`.
- **N-6** My mutant X3 survives, as it must: a test's own skip under `SLIP_REQUIRE_ALL=1` can only be checked by running it without clang, which I did.
- **N-7** The last review's "50 refusals" was a miscount: there are 49, before and after this round.

## Wrong-edit table (question 2)
I re-ran all 124 edits. 107 are caught by compile, 1 by referent only (`requalify-keep-vote-two-configurations`, as before), and 16 are unnoticed.

| case | naive edit | result |
|---|---|---|
| `two-view` | respell `Dep` to `acme::sub::Dep` | compile error |
| `two-view` | `Dep` left unqualified in `Mine` | compile error |
| `two-view` | `dep_val(d.v)` left unqualified | compile error |
| `two-view` | `b.cpp` `dep_val` respelled to `acme::sub::` | compile error |
| `two-view` | `const Dep &` left unqualified | compile error |
| `operator-r6c-coroutine` | `operator co_await` moves | compile error |
| `operator-r6c-defaulted-comparison` | `operator==` moves | compile error |
| `operator-r6c-conversion-kept` | `Dep` left unqualified in `Mine(Dep)` | compile error |
| `using-decl-u2-same-side-kept` | over-qualify `ext::helper()` | UNNOTICED (bytes only, as `why.md` says) |
| `using-decl-u2-same-side-kept` | using-declaration left in `legacy` | compile error |
| `using-decl-u2-same-side-kept` | using-declaration respelled to `acme::` | compile error |
| the four S4 (a) cases | call respelled / call left `legacy::` | UNNOTICED (bytes only, now stated) / compile error |
| `dependency-keeps-old-root` | 2 edits | compile errors |
| `new-root-already-used` | 3 edits | compile errors |
| `hazard-10-friend-and-elaborated-spec` | 2 edits | compile errors |

The 16 unnoticed edits fall into two groups:
- **Inherent, caught by bytes (9):**
  - the four S4 (a) "call respelled" edits;
  - the over-qualification in `using-decl-u2-same-side-kept`;
  - retargeting the alias in `alias-u3-none-reached-stayer-view`;
  - "pair anyway" in `directive-none-moves-untouched` and in `requalify-r2c-directive`;
  - "qualify pick" in `shape-s07-default-arg`.
- **Fail-closed refusals whose naive edit is correct (7):**
  - three R9 cases (`dependent-split-refused`, `dependent-split-context-moves-refused`, `dependent-adl-at-instantiation-refused`), deferred under Q-7;
  - `dependent-uninstantiated-witness-interim-refused` and the three `operator_unknown` cases, each of which says so in `why.md`.

None is a defect.

## Mutation table (question 5)
Each mutant was applied alone, the full transform test binary was run, and the file was reverted with `git checkout --`.

| # | mutant | result |
|---|---|---|
| N1 (neon M1) | SF-A extra-refusal check off | killed (`wp177_fr1_…`, `…_both_orders`) |
| N4 (neon M4) | `slip: ` prefix strip removed from `stderr:` matching | killed (same two tests) |
| X1 (SF-A) | extra refusals checked only when `expect.txt` lists refusals | killed by `…_both_orders` only |
| X2 (SF-A) | `has_refuse` set by any line containing "refuse" | killed (both tests) |
| X5 (SF-A) | extra-refusal loop stops after the first stdout `refuse(` line | killed (both tests) |
| X4 (SF-B) | `clang_skipped` never set (no clang) | killed at `transform.rs:3859`, so the compiler-free checks do run first |
| B0 / B1 | no mutant, no clang; without / with `SLIP_REQUIRE_ALL=1` | passes with SKIP / fails at 3878 |
| X3 (SF-B) | `SLIP_REQUIRE_ALL` assert in the skip branch disabled | survives (inherent, see N-6) |

Neon's claims hold up: both of its mutants that I re-ran are killed, and what I found agrees with its 0-bug sweep and its audit of all 200 cases.

## Form (question 6)
- **`spec:` lines:** in all 200 cases, every § cited in `why.md` appears in `spec:`.
- **Pin entries:** functions carry their parameter types; variables, types and function templates are bare; multi-entry pins are in first-declaration order.
- **Anchors:** all 49 are §11.2's first token, with relative `/` paths.
- **Other:** the only non-normative pin form I found is S-1's, and it is in a harness test, not a fixture.