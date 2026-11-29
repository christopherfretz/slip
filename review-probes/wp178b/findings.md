# WP-178 fix round 1: targeted re-review (FR1 head `dbe518b3`, worktree at `4a61749a`)

Reviewer: Opus subagent, 2026-11-28. Worktree `slip/.worktrees/rev-178b`, detached at `4a61749a` (FR1 merged with current main). All probes are in `.build/review-178/b/probes/` (none were made in the worktree; `git status --short` is empty):
- `zz_compile.py` gives `compile.log`;
- `zz_refs2.py` / `zz_refs2_lib.py` give `refs2.log`. This is review 177/178's referent script with two changes:
  - type strings drop every namespace qualifier, which removes a spelling artefact (`Dep` against `legacy::sub::Dep`);
  - the set of owned declared entities is compared too, which closes the first review's blind spot that hid M-4's stray `acme::DepFriend`;
- `zz_wrong.py` + `zz_wrong_extra.py` give `wrong.log` and `wrongtable.md`;
- `zz_form.py`.

## Summary

- **Scope.**
  - There are 199 `migrate` cases: WP-177's 52 and WP-178's 147.
  - 147 = 130 − 1 dropped (`requalify-r3-alias-component`, byte-identical to `alias-mixed-uses-respelled`; 09 §17 already says R3's alias component is tested there) + 18 added.
  - 37 of WP-178's cases are changed (`git diff 5aeebf50 4a61749a`, per case directory); I re-reviewed all 55 changed or added cases.
  - **No WP-177 case was changed by WP-178's commits.** All 52 are byte-identical between WP-177's tip `b3cbf2a2` and `4a61749a`. `dbe518b3` touches only `docs/wp/WP-178.md` and `tests/transform/migrate/`. The harness changes in the range (`stderr:`, `state: input`, the set comparison) are WP-177 FR1's, merged in `f98826c3`.
- **Harness.**
  - `cargo xtask transform --only migrate`: `0 passed, 0 failed, 199 xfail`, exit 0.
  - `cargo xtask transform --clang-lint --only migrate`: `clang-lint: 199 passed, 0 failed`, exit 0.
- **Clang.** I ran `clang++-19 -std=<std> -fsyntax-only -Wall -Wextra -pedantic` on every `pre/` and overlaid `post/`, in every configuration of every case.
  - There were 0 errors.
  - Warnings: `operator-r6c-new-delete` pre and post (`-Wnew-returns-null`, a default-on warning: S-B), and `move-inline-reopening-refused` pre (WP-177's, intended).
- **AST referents.** All 148 cases with a post-image are SAME under `zz_refs2`: every reference resolves to the same entity, with `legacy`/`acme` one name for owned code, and no owned entity is gained or lost.
  - `two-view` is SAME as written. It is SAME with 09's minimal edit too (W-A): both spellings resolve alike, so the fixture's bytes are what is wrong, not its semantics.
- **Wrong edits.** I re-ran the first review's table with the patterns updated for the changed cases, and added the new cases: 119 edits in all.
  - 18 are unnoticed and 1 is caught by referent only.
  - New defects: `operator-r6c-coroutine` and `operator-r6c-defaulted-comparison` (M-A, M-3's shape again).
  - The isolated S4 (a) cases are caught by bytes only, while their `why.md` says otherwise (S-A).

## Status of the first review's items

| Item | Status | Evidence |
|---|---|---|
| W-1 keep-vote | **closed** | `expect.txt:1` is `refuse(contested) a.cpp:7:10 pin none`. Derived from the text: `-DLOCAL_X` finds a local `X` (R2(0) votes `keep`), and the default configuration finds the dependency's `legacy::X` from a moving `g` (R2(b) fails, R4 votes `replace` `legacy::X`). `spec/edits.md` §5.4:931 gives `replace` with `keep` as `contested`; 09 §11.3's new row gives `pin none`; §11.2's anchor is the reference's token, `X` at 7:10. `why.md` now says the naive edit changes only the referent (`wrong.log`: caught by referent only). |
| Q-3 hazard-16 | **closed** (one doc slip: S-C) | 09 §9.4 (be247cba) gives `verified_with_residue`, with `not_compiled` per affected token. `test.txt` has `state: verified_with_residue` and `allow: residue`, and `post/` is present, which is right because a test that may write needs a `post/` (harness §6.2). |
| M-1 policy error | **closed** | `state: input` and `stderr: slip: policy: allow-overload legacy::swap: unknown entry`, matching 09 §3.1's new text (status 3). `expect.txt` is empty, which is right: an input run prints no `state` line. |
| M-2 using-decl-split | **closed** | `C1`/`C2` are global, so ADL adds nothing. Both naive edits fail ("no matching function for call to 'f'"). |
| M-3 operator-s4-stays-kept | **closed** | The global `static_assert(legacy::Dep{1} + legacy::Dep{2} == 3)` catches the naive move ("invalid operands"). |
| M-4 hazard-10 | **closed** | `static_cast<legacy::DepFriend *>(nullptr)` catches the naive elaborated specifier ("cannot initialize a parameter of type 'struct DepFriend *'"). |
| M-5 §17 pipeline cases | **closed with one wrong oracle** | `two-view` (W-A), `dependency-keeps-old-root` (right), `new-root-already-used` (right; see N-E for its xfail). |
| S-1 pin form | **closed** | One rule throughout all 50 refusals: a function has its parameter types (`legacy::g()`); variables, types and function templates are bare (`legacy::call`, `legacy::same`). Entries are in first-declaration order. Two 09 gaps remain: N-A (templates) and N-B (§20's stale order). |
| S-2 why.md of fail-closed refusals | **closed** | All six now say "the naive edit is correct here, but the walk cannot know it". `requalify-r12-crossing` now has a second expansion `NS dep`, and the body edit fails ("no member named 'dep' in namespace 'acme'"). |
| S-3 S4 (a) isolation | **closed, but see S-A** | The three cases now call qualified with no ADL use, and `hazard-06-…-uninstantiated` was added. The isolation is real, but the named wrong edit is now invisible except in bytes. |
| S-4 anchors | **closed** | `friend-first-declaration-refused`: `box.h:5:3` (`friend`), and `obs2.cpp` reads `Box::secret`, so the unqualified naive edit fails on access. `hazard-13`: `a.cpp:5:28`, the invocation. Both follow §11.2's anchor rule. |
| S-5 clause coverage | **mostly closed** | Added: R6c new/delete, coroutine, defaulted comparison and kept binding; R7 designator; R12 no-edit and read-only crossing; U2 "through"; U3 none-reached; R6b U6 and the unknown-set ordinary branch; `pasted`. U1, U3, U4, U5 and U7 are reasoned out in `INDEX.md` "Omitted", which I accept. Open as notes: "implicit_split for a conversion" cannot happen, because a conversion function or converting constructor is always a member (R6c keeps it), so `operator-r6c-conversion-split` is a kept case under a misleading name (N-C); U2's "kept when on the same side" half has no case (N-D). |
| S-6 xfail | **closed** | `dependent-operator-pattern-accepted` names `M4-R6, M4-V2a`. |
| N-1 | closed | `INDEX.md` Omitted and Dropped rewritten. |
| N-2 | closed | The exact duplicate is dropped; the others remain by §17's request. |
| N-3 | closed | `operator-dependent-uninstantiated-verified` added; right. |
| N-5 | **partly open** | `zz_form` still finds a § cited in `why.md` but missing from `spec:`: `dependent-uninstantiated-witness` (§3.3) and `s5-function-template-other-constraint-not-collision` (§2). `hazard-10/why.md:5` names `check(...)` for `ok(...)`. |
| Q-4 U2 byte form | **open (unruled)** | The fixture chose "a new line with the first's indentation". 09 U2 (line 629) still does not say; be247cba did not rule it. |
| Q-6 packages | **open for 09** | `udl-through-directive` is now `M4-R2, M4-R4`; WP-178.md asks the coordinator to update §17. |
| Q-7 | open, deferred | Recorded in WP-178.md as a later design question. |

## Findings

### wrong-oracle

**W-A `two-view`: the post-image qualifies a call that R6a (i) keeps.** The site is `two-view/post/mine.h:10`: `return legacy::sub::dep_val(d) + m.d.v + m.k;`.

Derivation:
- In `legacy::sub::combine(const Dep &d, …)`, `dep_val(d)` is unqualified with a class argument. Ordinary lookup finds the dependency's `legacy::sub::dep_val(const Dep &)`, and ADL finds it too, through `Dep`, whose namespace is `legacy::sub`. So `how` is `Both` (Kiln `spec/ast.md` §18.7, line 3375).
- `Both` is R6a's, not R2(b)'s (R2(b) requires `how` `Unqualified`). R6a keeps the call iff (i), (ii) and (iii) hold:
  - (i) post-image, `home(dep_val)` = `legacy::sub` (it is a dependency's, so it stays) **is the namespace of** the associated class `Dep`;
  - (ii) `acme`'s closure declares no non-function `dep_val`;
  - (iii) nothing is greedy.
- All three hold, so 09 keeps `dep_val(d)` as written. R4 qualifies only "if (i) or (ii) fails".

The fixture writes `legacy::sub::dep_val(d)`. That compiles and resolves to the same entity, and so does 09's minimal edit: I applied it to `post/`, and `zz_refs2` gives SAME and clang is clean (`wrong.log`: "R6a (i) keep … UNNOTICED"). So an engine that implements R6a as written fails this oracle. Compare `adl-home-is-associated-kept`, where WP-178 itself keeps the same shape.

Fix, either:
- (a) keep `dep_val(d)` in `post/mine.h` and add `M4-R2` to the `xfail` (R6a is M4-R2's); or
- (b) to keep the case inside M4-R1a's scope (ordinary lookup), make the call non-ADL. For example, `constexpr int dep_val(int v)` called as `dep_val(d.v)`, which R4 then rightly qualifies as `legacy::sub::dep_val(d.v)`.

(b) is closer to §17's intent for an M4-R1a pipeline case. Update `why.md:6-7` either way.

### must-fix

**M-A `operator-r6c-coroutine` and `operator-r6c-defaulted-comparison`: the named wrong edit is not caught (M-3's shape again).**
- The files are `operator-r6c-coroutine/why.md:8` ("moving `operator co_await` into `acme` fails to compile `co_await d`") and `operator-r6c-defaulted-comparison/why.md:8` ("moving `operator==` to `acme` fails to compile").
- Neither fails. Every user of the S4 (a) operator moves with it (`run`, `Wrap`'s defaulted `==`), so post-image ordinary lookup in `acme` finds the moved operator. Both naive post-images compile, and the assert holds (`wrong.log`: UNNOTICED). This breaks the WP's mutation rule.
- Fix: add a staying user, as M-3's fix did. I checked both, each in pre and post with clang 19 at `-Wall -Wextra -pedantic`:
  - **coroutine:** add at global scope `inline legacy::Task stays(legacy::DepAwaitable d) {\n  co_await d;\n}`, which the post-image respells to `inline acme::Task stays(…)`. The post compiles clean; the naive edit fails with "no member named 'await_ready' in 'legacy::DepAwaitable'".
  - **defaulted comparison:** add at global scope `struct GW {\n  legacy::Dep d;\n  constexpr bool operator==(const GW &) const = default;\n};\nstatic_assert(GW{{2}} == GW{{2}});`, unchanged in `post/`. The post compiles clean; the naive edit fails with "defaulted 'operator==' is implicitly deleted". A plain `static_assert(legacy::Dep{3} == legacy::Dep{3});` also works.

### should-fix

**S-A Isolated S4 (a) cases: `why.md` names a wrong edit that only the bytes can catch.**
- The files:
  - `s4-pointer-parameter/why.md:7`;
  - `s4-template-argument/why.md:7`;
  - `s4-dependency-template/why.md:8`;
  - `hazard-06-dep-template-customisation-point-uninstantiated/why.md:7`.
- Each says moving `hash_value` "breaks `legacy::hash_value(…)`" or "`call()`". That holds only if the qualified call is left as `legacy::` after the move. A requalifier respells it to `acme::hash_value(…)` by R3, and then everything compiles with the same referents (`wrong.log`: "call respelled", UNNOTICED; "call left legacy::", caught).
- This is inherent and right: S4 (a) is the guard for ADL uses that no observer records, so a program with no such use cannot show the loss. The fixture still catches the edit through the expected `post/` bytes (the block is wrapped, not renamed).
- Fix: say so in each `why.md`: "caught by bytes only: S4 (a) keeps `hash_value` for ADL uses no observer records; the qualified call is R3's either way". Or drop the "Wrong edit" sentence.

**S-B `operator-r6c-new-delete/pre/a.cpp:4` and `post/a.cpp:4` warn.** The warning is `-Wnew-returns-null` ("'operator new' should not return a null pointer unless it is declared 'throw()' or 'noexcept'"), and it is on by default. The rest of the area is warning-free (apart from WP-177's intended `move-inline-reopening-refused`). Fix: `static void *operator new(decltype(sizeof(0))) noexcept { return nullptr; }`. With that, clang is clean.

**S-C `hazard-16-inactive-if-uncovered/why.md:3` places the residue at "the `#if 0` token".** 09 §9.4 and `spec/edits.md` §8.4 make each affected **token** residue: `legacy` at `a.cpp:6:31` and `mine` at `6:39`, both `not_compiled`. The directive is not residue. `expect.txt` checks only the state, so the oracle is right, but the `why.md` misstates it. Fix the sentence.

### note

- **N-A Pin form for function templates (09 §11.2).**
  - The fixtures write function templates bare (`legacy::call`, `legacy::same`), consistently and as 09 §20's own table does.
  - §11.2 says only "a function is written with its parameter types; any other entity is written bare", and `INDEX.md` repeats it.
  - Add "a function template is written bare" to §11.2, or the template's head. Overloaded templates of one name would otherwise share an entry.
- **N-B 09 §20:1881 is stale on order.**
  - The table gives the interim twin `pin legacy::call, legacy::helper(legacy::Mine)`.
  - §11.2's later rule (first-declaration order) gives `legacy::helper(legacy::Mine), legacy::call`: `helper` is at `a.cpp:6`, `call` at `a.cpp:10`.
  - The fixture `dependent-split-context-moves-interim-refused/expect.txt` follows §11.2, which is right. 09 §20 should be amended to match.
- **N-C `operator-r6c-conversion-split` is a kept case.** Its outcome is right: a member conversion function and a converting constructor are kept. But its name says "split", and `INDEX.md` says "cross-side member conversion kept". By R6c an implicit conversion can never be `implicit_split`, because the chosen function is always a member. Consider renaming it `operator-r6c-conversion-kept`.
- **N-D U2 "kept when the using-declaration and `ctx(p)` are on the same side" has no case.** Only the other-side half is covered (`using-decl-u2-other-side`, which is right: R4 to `ext::helper`).
- **N-E `new-root-already-used`'s `xfail: needs M4-R1b`.**
  - The post-image needs M4's wrap (`} namespace acme {` after `clash`), which is M4-M1b.
  - M4-M1b and M4-R1b are both wave 2, so the order in which they land is not fixed.
  - Use `M4-M1b, M4-R1b`. The same holds for WP-178's older `hazard-07` (`M4-R1a` with a wrap), which is outside this round.
- **N-F Wrong edits caught by bytes only, by design.**
  - `alias-u3-none-reached-stayer-view`: retargeting the unused `L` (none reached is the clause itself).
  - `requalify-r7-designator`: its `why.md` "wrong edit" (`.::x`) is not valid syntax.
  - `requalify-keep-vote-two-configurations`: caught by referent only. Making the local `X` 2, with a per-configuration assert, would make it a compile catch. Optional, since a refusal case has no post-image.
- **N-G Carried from the first review (see the status table).** The N-5 remainders: `dependent-uninstantiated-witness` cites §3.3 and `s5-function-template-other-constraint-not-collision` cites §2, neither in its `spec:` lines; and `hazard-10/why.md:5` says `check(...)` for `ok(...)`. Q-4 (U2 byte form) and Q-6 (§17 package names) are still for 09 to settle.
- **N-H** `dependency-keeps-old-root/why.md:1` calls the case "end-to-end operator pattern". "Operator" here means the operator's motivating shape, not `operator`; reword it.

## Per-case table (changed and added WP-178 cases)

I derived each outcome from 09 before reading `expect.txt` or `post/`. "agrees" means the post-image, or the reason, pin set and anchor, is what 09 gives (for anchors, §11.2's rule). The wrong-edit column is from `wrong.log`.

| case | change | my derivation | agrees | naive edit caught |
|---|---|---|---|---|
| `adl-greedy-in-home-refused` | pin form | R6a (iii) `adl_captured` at `process` 8:10, `{E}` | yes | yes |
| `adl-hidden-friend-refused` | pin form | R6a (ii) `adl_only` at `describe` 8:28, `{ctx}` | yes | yes |
| `alias-in-moved-block-respelled-from-root` | spec line | U3 + R3 (s04) | yes | yes |
| `dependent-adl-at-instantiation-interim-refused` | why | R9 interim: found set {`legacy::helper(Dep)`} stays; moving ctx → `{call}`; 5:10 | yes | fail-closed (stated) |
| `dependent-found-set-stays-interim-refused` | why | interim `{call}` 8:10 | yes | yes |
| `dependent-operator-pattern-accepted` | xfail | R6b (iii) + G-pat, verified | yes | n/a |
| `dependent-split-context-moves-interim-refused` | pin order | interim: movers of set + ctx, first-declaration order `helper(Mine)`, `call` | yes (09 §20 stale: N-B) | yes |
| `dependent-split-interim-refused` | why | interim, ctx stays (S3) → `{helper(Mine)}` | yes | fail-closed |
| `dependent-split-refused` | spec line | `dependent_split` `{helper(Mine)}` 11:10 | yes | fail-closed |
| `dependent-uninstantiated-witness-interim-refused` | why | interim `{call}` 5:10 | yes | fail-closed (stated) |
| `friend-first-declaration-refused` | anchor; `obs2` reads `secret` | U4 `friend_first_declaration` at `friend` 5:3, pin `{Box}` | yes | yes (both) |
| `hazard-07-dep-template-specialisation` | spec line | S1 + M3 wrap; R4 `legacy::Traits` | yes | n/a |
| `hazard-10-friend-and-elaborated-spec` | assert through the type | U4 + R7 → `legacy::DepFriend` ×2 | yes | yes (both) |
| `hazard-13-readonly-macro-body-refused` | anchor | 2r `macro_body` at the invocation 5:28, `{mine}` | yes | yes |
| `hazard-16-inactive-if-uncovered` | state | §9.4 → `verified_with_residue`, `allow: residue` | yes (why: S-C) | bytes |
| `migrate-policy-unknown-entry` | state, stderr | §3.1: input, status 3, the line | yes | n/a |
| `operator-builtin-greedy-refused` | pin form | R6b (ii) at `\|` 4:30, `{Bits, g()}` | yes | yes |
| `operator-s4-stays-kept` | staying user | S4 (a) + M4; R4 `legacy::Dep` | yes | yes |
| `operator-split-refused` | pin form | R6b (i), ordinary route, `{E}` at `<<` 8:50 | yes | yes |
| `operator-udir-unknown-refused` | why | WP-3722 interim, `pin none` at `==` 14:65 | yes | fail-closed (stated) |
| `operator-unknown-operand-refused` | why | U2, ADL route → `pin none` at `<<` 16:42 | yes | fail-closed (stated) |
| `planted-greedy-operator-template` | pin form | R6b (ii) at `+` 4:32, `{Mode, sum()}` | yes | yes |
| `planted-hash-value-template` | pin form | R6a (iii) `{E}` 10:10 | yes | yes |
| `planted-swap-template` | pin form | R6a (iii) `{E}` 17:10 | yes | yes |
| `planted-to-string-template` | pin form | R6a (iii) `{E}` 10:10 | yes | yes |
| `rangefor_begin` | spec line | S4 (a) hook list + M4 | yes | yes |
| `requalify-keep-vote-two-configurations` | reason, pin | `contested` at `X` 7:10, `pin none` | yes | referent only |
| `requalify-r11-arrival-readonly-refused` | pin form | R11 read-only `not_owned` at `helper` 3:35, `{helper()}` | yes | yes |
| `requalify-r12-crossing` | second expansion | `crossing` at `NS` 6:28, `{mine}`; `NS dep` silent | yes | yes |
| `s4-assoc-namespace-not-side` | why, spec | S4 namespace-of (s10) | yes | yes |
| `s4-dependency-template` | S4 (a) isolated | the dependency template's namespace holds it; M4 trailing wrap; R3 `acme::sub::Mine` | yes | bytes only (S-A) |
| `s4-pointer-parameter` | S4 (a) isolated | pointer → `Dep` holds it; M4 | yes | bytes only (S-A) |
| `s4-template-argument` | S4 (a) isolated | template arg `Dep` holds it; M4 | yes | bytes only (S-A) |
| `shape-s01-vector-targ-arrival` | pin form | R6a (iii) `{E}` | yes | yes |
| `shape-s05-externc-udl` | spec line | U1 retarget, S1 wrap | yes | yes |
| `udl-through-directive` | xfail `M4-R2, M4-R4` | U1 retarget | yes | yes |
| `using-decl-split` | non-ADL arguments | U2 split, copy then `using acme::f;` (form unruled: Q-4) | yes | yes (both) |
| `alias-u3-none-reached-stayer-view` | new | U3 none reached + stayer view → kept; R3 `acme::sub::mine` | yes | bytes (N-F) |
| `binding-get-kept` | new | S4 (a) (`get`, `{DepPair}`) + M4; R6c keeps the binding | yes | yes |
| `dependency-keeps-old-root` | new | R4 `legacy::Status`/`legacy::ok`; R3 `acme::Service` | yes | yes |
| `hazard-06-dep-template-customisation-point-uninstantiated` | new | S4 (a) alone; M4 | yes | bytes only (S-A) |
| `macro-pasted-refused` | new | tier 3 paste needing R4 → `pasted` at `PASTE` 4:28, ordinary route `{ctx}` = `{g()}` | yes | yes |
| `new-root-already-used` | new | S5 keeps `clash` (M4 wrap); R5 (c1) `::helper`; R11 (c3) `::shared_val` in the resident | yes (xfail: N-E) | yes (3) |
| `operator-dependent-uninstantiated-verified` | new | §20 r3 second half: verified | yes | n/a |
| `operator-r6b-u6-unknown-refused` | new | U6 (66 > 64), ADL route → `pin none` at `+` 21:12 | yes | fail-closed (stated) |
| `operator-r6b-unknown-ordinary-refused` | new | U2, `Unqualified`, fails (i) alone → ordinary route `{E}` at `<<` 13:24 | yes | yes |
| `operator-r6c-conversion-split` | new | conversions are members → kept; R4 in `Mine` | yes (name: N-C) | yes |
| `operator-r6c-coroutine` | new | S4 (a) keeps `operator co_await`; R6c keeps it; R4/R3 | yes | **no (M-A)** |
| `operator-r6c-defaulted-comparison` | new | S4 (a) keeps `operator==`; R6c keeps it | yes | **no (M-A)** |
| `operator-r6c-new-delete` | new | members move with the class; kept | yes (warning: S-B) | n/a |
| `requalify-r12-crossing-readonly-refused` | new | R1 before R12: `not_owned` at the invocation `dep/ro.h:3:33`, `{mine}` | yes | yes |
| `requalify-r12-macro-no-edit` | new | R2 (a) holds → silent; R3 `acme::mine` | yes | yes |
| `requalify-r7-designator` | new | designators: class scope, R2(0) → kept | yes | bytes (N-F) |
| `two-view` | new | R4 `legacy::sub::Dep`; **R6a (i) keeps `dep_val(d)`** | **NO (W-A)** | yes |
| `using-decl-u2-other-side` | new | found through an other-side using-declaration → R4 `ext::helper()` | yes | yes |

## Wrong-edit table (the first review's, re-run and extended: 119 edits)

The method is the first review's. The edit is applied to `pre/` or `post/`. Each configuration is compiled with `clang++-19`; if that passes, the referents are compared with `zz_refs2` against `pre/`. "caught (compile)" includes a failed `static_assert`.

| case | naive edit | result |
|---|---|---|
| `adl-both-kept-by-context` | qualify legacy::fn | caught (compile): no member named 'fn' in namespace 'legacy'; did you mean simply 'fn'? |
| `adl-callee-moves-arg-stays-qualified` | fn(d) left unqualified | caught (compile): use of undeclared identifier 'fn'; did you mean 'acme::fn'? |
| `adl-greedy-elsewhere-qualified` | process(d) left unqualified | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `adl-greedy-in-home-refused` | plain move | caught (compile): static assertion failed due to requirement 'call() == 1' |
| `adl-greedy-in-home-refused` | qualify acme::process(v) | caught (compile): static assertion failed due to requirement 'call() == 1' |
| `adl-hidden-friend-greedy-kept` | qualify acme::to_string | caught (compile): static assertion failed due to requirement 'acme::to_string(acme::Mine{}) == 1' |
| `adl-hidden-friend-refused` | move g with the block | caught (compile): static assertion failed due to requirement 'acme::sub::g() == 4' |
| `adl-home-is-associated-kept` | qualify legacy::hook | caught (compile): use of undeclared identifier 'legacy' |
| `adl-suppressed-by-object` | tag(d) left unqualified | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `alias-in-moved-block-respelled-from-root` | alias kept as bytes | caught (compile): static assertion failed due to requirement 'acme::g() == 11' |
| `alias-kept` | retarget | caught (compile): no namespace named 'sub' in namespace 'acme'; did you mean 'legacy::sub'? |
| `alias-mixed-uses-respelled` | retarget | caught (compile): no member named 'Dep' in namespace 'acme::sub'; did you mean 'legacy::sub::Dep'? |
| `alias-mixed-uses-respelled` | keep L::Mine | caught (compile): no member named 'Mine' in namespace 'legacy::sub'; did you mean 'acme::sub::Mine'? |
| `alias-retargeted` | keep | caught (compile): use of undeclared identifier 'legacy' |
| `alias-u3-none-reached-stayer-view` | retarget L | **UNNOTICED** |
| `binding-get-kept` | S4 not applied: get moves | caught (compile): use of undeclared identifier 'get' |
| `binding-get-split-refused` | plain move | caught (compile): use of undeclared identifier 'get' |
| `dependency-keeps-old-root` | Status left unqualified in moved Service | caught (compile): unknown type name 'Status'; did you mean 'legacy::Status'? |
| `dependency-keeps-old-root` | ok(2) left unqualified | caught (compile): use of undeclared identifier 'ok'; did you mean 'legacy::ok'? |
| `dependent-adl-at-instantiation-refused` | qualify legacy::helper | caught (compile): no viable conversion from 'ext::Ext' to 'Dep' |
| `dependent-adl-at-instantiation-refused` | no edit | **UNNOTICED** |
| `dependent-found-set-stays-interim-refused` | no edit (unqualified) | caught (compile): use of undeclared identifier 'helper' |
| `dependent-split-context-moves-refused` | no edit (everything moves) | **UNNOTICED** |
| `dependent-split-context-moves-refused` | qualify legacy::helper | caught (compile): no viable conversion from 'acme::Mine' to 'Dep' |
| `dependent-split-context-moves-refused` | qualify acme::helper | caught (compile): no viable conversion from 'legacy::Dep' to 'Mine' |
| `dependent-split-refused` | no edit (Mine block moves, call stays) | **UNNOTICED** |
| `dependent-split-refused` | qualify legacy::helper | caught (compile): no viable conversion from 'acme::Mine' to 'Dep' |
| `dependent-split-refused` | qualify acme::helper | caught (compile): no viable conversion from 'legacy::Dep' to 'Mine' |
| `dependent-uninstantiated-witness-interim-refused` | no edit | **UNNOTICED** |
| `directive-block-scope-reach` | pair at file scope | caught (compile): reference to 'x' is ambiguous |
| `directive-captured-in-own-file-respelled` | pair, helper() not respelled | caught (compile): call to 'helper' is ambiguous |
| `directive-destination-undeclared-qualifies` | pair before acme is declared | caught (compile): expected namespace name |
| `directive-none-moves-untouched` | pair anyway | **UNNOTICED** |
| `directive-paired` | no pair | caught (compile): use of undeclared identifier 'mine'; did you mean 'acme::mine'? |
| `directive-paired` | retarget instead of pair | caught (compile): use of undeclared identifier 'dep'; did you mean 'legacy::dep'? |
| `directive-retargeted` | directive kept | caught (compile): expected namespace name |
| `friend-first-declaration-refused` | plain move, friend unqualified | caught (compile): 'secret' is a private member of 'acme::Box' |
| `friend-first-declaration-refused` | plain move, friend qualified legacy::probe | caught (compile): use of undeclared identifier 'legacy' |
| `friend-hidden-moves-with-class` | qualify the friend | caught (compile): friend declaration of 'peek' does not match any declaration in namespace 'acme' |
| `friend-qualified` | keep legacy:: | caught (compile): use of undeclared identifier 'legacy' |
| `friend-unqualified-redeclares` | keep unqualified | caught (compile): 'secret' is a private member of 'acme::Box' |
| `hazard-03-adl-moved-callee-staying-arg` | op(d) left unqualified | caught (compile): use of undeclared identifier 'op'; did you mean 'acme::op'? |
| `hazard-04-adl-staying-callee-moved-arg` | dep_fn(m) left unqualified | caught (compile): use of undeclared identifier 'dep_fn'; did you mean 'legacy::dep_fn'? |
| `hazard-05-adl-operator-split` | plain move | caught (compile): invalid operands to binary expression ('acme::Val' and 'acme::Val') |
| `hazard-06-dep-template-customisation-point` | S4 not applied | caught (compile): use of undeclared identifier 'hash_value' |
| `hazard-06-dep-template-customisation-point-uninstantiated` | S4 not applied, call respelled | **UNNOTICED** |
| `hazard-06-dep-template-customisation-point-uninstantiated` | S4 not applied, call left legacy:: | caught (compile): no member named 'hash_value' in namespace 'legacy'; did you mean 'acme::hash_value'? |
| `hazard-09-destination-collision-and-capture` | Clash moves (S5 off) | caught (compile): no member named 'g' in namespace 'acme'; did you mean 'legacy::g'? |
| `hazard-09-destination-collision-and-capture` | helper() kept | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `hazard-10-friend-and-elaborated-spec` | friend fixed, elaborated specifier left | caught (compile): cannot initialize a parameter of type 'struct DepFriend *' with an rvalue of type 'legacy: |
| `hazard-10-friend-and-elaborated-spec` | friend left | caught (compile): 'secret' is a private member of 'acme::Host' |
| `hazard-13-readonly-macro-body-refused` | plain move | caught (compile): use of undeclared identifier 'legacy' |
| `macro-pasted-refused` | plain move | caught (compile): use of undeclared identifier 'dep_val'; did you mean 'legacy::dep_val'? |
| `new-root-already-used` | moved(): helper() not ::-qualified | caught (compile): static assertion failed due to requirement 'acme::moved() == 3' |
| `new-root-already-used` | resident(): shared_val() not ::-qualified | caught (compile): static assertion failed due to requirement 'acme::resident() == 111' |
| `new-root-already-used` | clash moves (S5 off) | caught (compile): redefinition of 'clash' |
| `operator-builtin-greedy-refused` | plain move | caught (compile): static assertion failed due to requirement 'acme::g() == 3' |
| `operator-hidden-by-nearer-namespace-refused` | plain move | caught (compile): invalid operands to binary expression ('N::P' and 'N::P') |
| `operator-r6b-u6-unknown-refused` | plain move | **UNNOTICED** |
| `operator-r6b-unknown-ordinary-refused` | operator<< moves, caller stays (M4 wrap) | caught (compile): reference to overloaded function could not be resolved; did you mean to call it? |
| `operator-r6c-conversion-split` | omit legacy:: in Mine(Dep) | caught (compile): unknown type name 'Dep'; did you mean 'legacy::Dep'? |
| `operator-r6c-coroutine` | S4 not applied: operator co_await moves | **UNNOTICED** |
| `operator-r6c-defaulted-comparison` | S4 not applied: operator== moves | **UNNOTICED** |
| `operator-s4-stays-kept` | S4 not applied: operator+ moves with caller | caught (compile): invalid operands to binary expression ('legacy::Dep' and 'legacy::Dep') |
| `operator-split-refused` | move operator<<, caller stays (M4 wrap) | caught (compile): invalid operands to binary expression ('other::Stream' and 'int') |
| `operator-udir-unknown-refused` | plain move | **UNNOTICED** |
| `operator-unknown-operand-refused` | plain move, operand respelled | **UNNOTICED** |
| `planted-cpo` | cpo_fn(d) left unqualified | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `planted-greedy-operator-template` | plain move | caught (compile): static assertion failed due to requirement 'acme::sum() == 3' |
| `planted-hash-value-template` | plain move | caught (compile): static assertion failed due to requirement 'g() == 1' |
| `planted-swap-template` | plain move | caught (compile): static assertion failed due to requirement 'g() == 1' |
| `planted-to-string-template` | plain move | caught (compile): static assertion failed due to requirement 'g() == 1' |
| `range-for-adl-begin-split-refused` | plain move | caught (compile): invalid range expression of type 'acme::Range'; no viable 'begin' function available |
| `rangefor_begin` | S4 not applied: begin/end move | caught (compile): invalid range expression of type 'legacy::DepRange'; no viable 'begin' function available |
| `readonly-template-adl-split-refused` | hook and Mine both move | caught (compile): use of undeclared identifier 'hook' |
| `readonly-template-adl-split-refused` | Mine moves, hook stays (wrap) | caught (compile): use of undeclared identifier 'hook' |
| `requalify-keep-vote-two-configurations` | keep as silence: legacy::X in both configurations | caught (referent only) |
| `requalify-keep-vote-two-configurations` | keep in both configurations (X unqualified) | caught (compile): use of undeclared identifier 'X'; did you mean 'legacy::X'? |
| `requalify-r1-readonly-template-adl-split-refused` | rename block (Mine moves) | caught (compile): use of undeclared identifier 'hook' |
| `requalify-r1-readonly-user-refused` | rename block, dep untouched | caught (compile): use of undeclared identifier 'legacy' |
| `requalify-r10-root-shadowed` | no leading :: | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `requalify-r11-arrival-owned` | helper() kept | caught (compile): static assertion failed due to requirement 'acme::resident() == 1' |
| `requalify-r11-arrival-readonly-refused` | move helper | caught (compile): static assertion failed due to requirement 'acme::dep_user() == 1' |
| `requalify-r12-crossing` | edit the body (#define NS acme::) | caught (compile): no member named 'dep' in namespace 'acme'; did you mean 'legacy::dep'? |
| `requalify-r12-crossing-readonly-refused` | plain move | caught (compile): use of undeclared identifier 'legacy' |
| `requalify-r12-macro-no-edit` | edit the body (#define NS acme::) | caught (compile): no member named 'dep' in namespace 'acme'; did you mean 'legacy::dep'? |
| `requalify-r2-local-scope-kept` | qualify f() | caught (compile): static assertion failed due to requirement 'Leaf{}.via() == 4' |
| `requalify-r2c-directive` | pair anyway | **UNNOTICED** |
| `requalify-r5-captured` | helper() kept | caught (compile): static assertion failed due to requirement 'acme::g() == 1' |
| `s4-assoc-namespace-not-side` | S4 by same side: operator<< moves | caught (compile): invalid operands to binary expression ('Stream' and 'acme::sub::Mine') |
| `s4-dependency-template` | S4 not applied, call respelled | **UNNOTICED** |
| `s4-dependency-template` | S4 not applied, call left legacy:: | caught (compile): no member named 'hash_value' in namespace 'legacy'; did you mean 'acme::hash_value'? |
| `s4-no-root-parameter-moves` | S4 pins operator<< (stays) | caught (compile): invalid operands to binary expression ('other::Stream' and 'int') |
| `s4-pointer-parameter` | S4 not applied, call respelled | **UNNOTICED** |
| `s4-pointer-parameter` | S4 not applied, call left legacy:: | caught (compile): no member named 'hash_value' in namespace 'legacy'; did you mean 'acme::hash_value'? |
| `s4-template-argument` | S4 not applied, call respelled | **UNNOTICED** |
| `s4-template-argument` | S4 not applied, call left legacy:: | caught (compile): no member named 'hash_value' in namespace 'legacy'; did you mean 'acme::hash_value'? |
| `s4-use-holds-callee` | S4 (b) not applied | caught (compile): use of undeclared identifier 'hook' |
| `s4-use-holds-function-template` | S4 (b) not applied | caught (compile): use of undeclared identifier 'hook' |
| `s5-class-by-name` | Widget moves | caught (compile): redefinition of 'Widget' |
| `s5-function-against-object-pinned` | f moves | caught (compile): redefinition of 'f' as different kind of symbol |
| `s5-function-template-same-key-pinned` | pick moves | caught (compile): redefinition of 'pick' |
| `s5-hidden-friend-against-object-pins-class` | C moves | caught (compile): redefinition of 'describe' as different kind of symbol |
| `s5-same-signature-pinned` | compute moves | caught (compile): redefinition of 'compute' |
| `shape-s01-vector-targ-arrival` | qualify acme::process(v) (s01 POST) | caught (compile): static assertion failed due to requirement 'call() == 1' |
| `shape-s05-externc-udl` | directive kept | caught (compile): no namespace named 'literals' in namespace 'legacy'; did you mean 'acme::literals'? |
| `shape-s07-default-arg` | qualify pick | **UNNOTICED** |
| `shape-s09-macro-both` | edit the body (#define QUAL(x) acme::x) | caught (compile): use of undeclared identifier 'acme' |
| `shape-s12-dep-operator-pattern` | plain move | caught (compile): invalid operands to binary expression ('N::P' and 'N::P') |
| `two-view` | respell legacy::sub::Dep to acme::sub::Dep | caught (compile): no member named 'Dep' in namespace 'acme::sub' |
| `two-view` | Dep left unqualified in moved Mine | caught (compile): unknown type name 'Dep' |
| `two-view` | R6a (i) keep: dep_val(d) unqualified (09 minimal edit) | **UNNOTICED** |
| `udl-through-directive` | directive kept | caught (compile): use of undeclared identifier 'legacy' |
| `using-decl-captured-refused` | split the using-declaration | caught (compile): static assertion failed due to requirement 'user::g() == 1' |
| `using-decl-class-scope` | keep using | caught (compile): use of undeclared identifier 'legacy' |
| `using-decl-respelled` | keep | caught (compile): use of undeclared identifier 'legacy' |
| `using-decl-split` | respell alone | caught (compile): no matching function for call to 'f' |
| `using-decl-split` | keep | caught (compile): no matching function for call to 'f' |
| `using-decl-u2-other-side` | helper() left unqualified | caught (compile): use of undeclared identifier 'helper'; did you mean 'ext::helper'? |

The 18 unnoticed edits fall into these groups:
- **Defects:** `operator-r6c-coroutine` and `operator-r6c-defaulted-comparison` (M-A).
- **09's minimal edit, unnoticed because it is right:** `two-view` "R6a (i) keep" (W-A: the fixture's bytes are the wrong ones).
- **Inherent, caught by bytes:** the four S4 (a) "call respelled" edits (S-A); `alias-u3-…` (N-F); `directive-none-moves-untouched` and `requalify-r2c-directive` (pair anyway); `shape-s07-default-arg` (as in the first review).
- **Fail-closed refusals whose naive edit is correct:** `dependent-split-refused`, `-context-moves-refused`, `dependent-adl-at-instantiation-refused`, `dependent-uninstantiated-witness-interim-refused`, `operator-unknown-operand-refused`, `operator-udir-unknown-refused` and `operator-r6b-u6-unknown-refused`. Every `why.md` now says so, except the three R9 non-interim cases, which are Q-7's (deferred).

The first review's four defect rows (`using-decl-split` ×2, `operator-s4-stays-kept` and `hazard-10` elaborated) are now caught by compile. So is `friend-first-declaration-refused` (unqualified) and `requalify-r12-crossing` (the body edit).
