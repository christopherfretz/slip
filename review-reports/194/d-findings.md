# Re-check d of WP-194 FR3 (head `b09c7c15c`): FIX

FIX, for one MF finding and four SF test gaps:
- **MF-D1:** FR3's new `pin none` refusal is wrong when another observer's pin would cure it, and the cure loop then stalls.
- **SF-D1 to SF-D4:** in each, the head is correct but no non-`zz` test kills the mutant. Three of these mutants produce a broken post-image that clang rejects; the fourth (Q4a) silently accepts a broken image.

Apart from that, classes D and A hold as classes against every attack in Q2 and Q3. No probe produced a wrong image on the head, and all regressions pass.

- **Probes:** `crates/slip_refactor/tests/zz_review194d.rs` in `/Volumes/AgentWork/slip-helper/slip/.worktrees/review-194d`, committed locally as `cdf47c0ed` and `a6b168eee`, not pushed.
- **Clang checks:** every probe compiles the pre-image and post-image with `clang++-19 -std=c++20` in every view, then runs the cure loop.
- **Scratch:** `/Volumes/AgentWork/slip-helper/.build/review-194/d/`.
- **`findings.md` was not written:** the harness refused the file, so this message is the review.
- **Cleanup:** the test root `/build/slip-helper/zz-review194d` is removed.

## Findings

### MF-D1: the first-opening rule's `pin none` hides pins that cure

- **Bug class:** "every refusal cures". The pins are taken from one observer's movers, but the cure is global. "No mover parsed here" is not the same as "no pin cures".

**Probe `zz_d_q4_no_pin_path_needed::q4g`:**
- `b.h` reopens `legacy::v1` without `inline`, and its only mover `m` sits under `#ifdef A`.
- Views: `a.cpp -DA` and `b.cpp`. Only in `b.cpp` does the opening land in `acme` first, so only `b.cpp` sees the culprit.
- Clang pre: ok in both views.
- Slip on the head: `refuse(inline_reopening) b.h:2:20 pin none` every round, with the note "no pin cures this … write `inline` on this opening". The loop never converges.
- `a.cpp` alone: accepted, no refusal.
- `stay legacy::v1::m()` added by hand (`zz_d_q4g_pinned_cures`, trace in `zz_d_dbg_q4g`): accepted, clang post ok in both views. So the note is false: a pin does cure.

**Probe `zz_d_q4_class_c::q4d2`:**
- The same shape without `c.h`/`dep/d.h` (trace in `zz_d_dbg_q4d2`).
- `a.cpp` alone gives `pin legacy::v1::m()`.
- With both views, `b.cpp`'s `pin none` absorbs that pin in `merge_pin_set`, giving NOCONV `pin none`.
- With `m` pinned by hand there is no refusal and no edit. The named user action also works: `zz_d_q7_user_action_cures` is accepted, clang ok.

**The refusal itself is needed.** Mutant Q4a turns the no-pin path (`wrap.rs` around 1676) into `continue`. With it, q4g is silently accepted, and `b.cpp`'s post fails with `non-inline namespace cannot be reopened as inline`.

**Fix direction:** the no-pin path should pin the movers of that opening's root taken from the basis (every observer). `pin none` is right only when the basis has no such mover. Alternatively, the merge must not let an observer that has zero movers absorb another observer's pins.

**Tests to land:**
- q4g and q4d2 as non-`zz` class C variants: the first round pins `legacy::v1::m()`, then converges with clang ok.
- Q4a must die on q4g.

### SF-D1: no test covers identifiers in the bodies of nested expansions

- **Bug class:** class D. Through a depth-2 expansion, a copied opening's tokens mean something else at the copy point.
- **Mutant D1:** keep only top-level expansion bodies.
- **Probes:** `zz_d_q2_class_d::q2f2` and `zz_d_mutant_shapes::q2f2b`.
- **Shape:** `#define INNER visibility("default")`, `#define VIS __attribute__((INNER))`, `namespace VIS legacy {`, then `#define visibility )` in the window.
- **Head:** `refuse(directive) a.h:4:1`, then cured, clang ok.
- **Under D1:** accepted, and the post fails: `expected ')'`.

### SF-D2: no test covers enclosing names that share the opening's extent

- **Bug class:** class D. A middle component of a nested opening becomes a macro at the copy point.
- **Mutant D2:** put only `op.decl`'s name in the set.
- **Probes:** `q2m` and `zz_d_mutant_shapes::q2mb`.
- **Shape:** `namespace legacy::mid::v1 {`, then `#define mid zz` in the window.
- **Head:** `refuse(directive) a.h:2:1`, then cured.
- **Under D2:** accepted, and the post fails: `no member named 'mid' in namespace 'legacy'`.

### SF-D3: no test covers the parentheses branch of `header_bytes_plain`

- **Bug class:** class D. The tokens of an attribute Kiln dropped change meaning at the copy point. This is d15's mechanism, but without any `[`.
- **Mutant D5:** let `(` and `)` count as plain bytes.
- **Probe:** `zz_d_mutant_shapes::q2n`.
- **Shape:** `namespace __attribute__((frob(X))) legacy {`, then `#define X )` in the window.
- **Head:** `refuse(directive) a.h:2:1`, then cured.
- **Under D5:** accepted, and the post fails: `expected identifier or '{'`.

### SF-D4: no test covers the no-pin path

- Mutant Q4a survives every non-`zz` test. It is covered by q4g above.

### N-D1: HA1 (a) checking only the word `inline`

- Mutant A1 (only `inline` checked against `pp.defs()`) survives. It is probably equivalent: other words in the run are already Unclear through the whitelist or the AST names.

### N-D2: barrier written but never read

- `ConditionalSplit` is written at `members.rs:1031` and never read, which confirms K3b. A follow-up should drop it or give it a reader.

### N-D3: one flaky failure in `relocate_blocks`

- `relocate_blocks::driver_runs_assigned_cases` failed once under H1b with "slip-reduce-…-basis: No such file or directory". Log: `.build/review-194/d/mut/H1b.log`.
- It passed on the H1b re-run and in every other run. It looks like a race in the test harness's scratch files, not FR3.

## Q1: re-check c's findings

All of re-check c's probes pass on the head:
- h4 no longer churns;
- k4 gives no edit and no refusal;
- h1–h3 converge.

The non-`zz` tests that fail without each fix (I re-ran the mutants):

| Finding | Mutant | Non-`zz` killer |
|---|---|---|
| WA-C1 | R1a, R1b, R1d, R1h, R1i, K7c | `class_d_header_identifiers_redefined_refuse`; `class_d_copied_header_means_the_same` (K7c) |
| WA-C2 | C4, R2e, H1a, H1c, R2b | `p04c_owned_inline_macro_gets_the_full_wrap_exactly`; `class_a_written_inline_one_predicate`; `inline_culprits_checks_every_answer` |
| MF-C1 / SF-C1 | R3 | `class_c_nothing_to_move_is_never_edited_or_refused`, `class_c_every_refusal_cures` and about 25 others |
| SF-C2 | C1 | `relocate::wrap::tests::class_d_rule_fails_closed` |
| SF-C3 | C2 | `class_d_header_identifiers_redefined_refuse` (d13) |
| N-C1 | K7d | `class_d_copied_header_means_the_same`, `class_d_header_identifiers_redefined_refuse` |

## Q2: class D attacks

Every probe has clang pre ok and post ok after the cure.

| Attack | Probes | Head result |
|---|---|---|
| Argument-only identifier, including an empty argument | q2a1, q2a2 | `directive`, cured |
| Depth-2 and depth-3 bodies, an undefined intermediate, an uninvoked function-like macro | q2b1–q2b4 | `directive`, cured |
| `push_macro`/`pop_macro` pairs | q2c1, q2c2, q2c3 (q2c3 is an over-refusal) | `directive`, cured |
| `#undef`; a read-only member include that redefines | q2k, q2i | `directive`, cured |
| Definition differing by observer | q2d1 | `directive`, cured |
| Definition differing by observer, `-D` | q2d2 | `macro_body`, cured |
| Copy point in a different file | q2e1 | `include_split`, then accepted (`plan_wrap` refuses chains that span files) |
| Copy point in a different file, control | q2e2 | accepted |
| Attribute from an expansion that expands another | q2f1–q2f3 | `directive`, cured |
| `__FILE__` with `#line`; `__has_cpp_attribute` | q2g1, q2g2 | `directive` through the Builtin row, cured |
| `__has_include` | not probed separately | same lazy Builtin path as q2g2 |
| Middle component; middle opening | q2m, q2m2 | `directive`, cured |
| Owned-macro opening; define then undef before the run | q2h, q2l | `macro_body`; `directive` (over-refusal); both cured |

## Q3: class A and HA1

- **The port is exact.** The ported block in `opening.rs` diffs against `blocks.rs` at `97e296031` only by HA1.
- **HA1 (a):**
  - `-Dinline=` in one view (q3a): `inline_mismatch`, cured.
  - `#define inline` in one TU only (q3c): `inline_mismatch`, cured.
  - Defined after the opening (q3b): `inline_mismatch`, a correct over-refusal because `defs()` is not positional; cured.
  - Read-only first declaration (q3d): `inline_mismatch`, cured.
  - Predefined macros: covered, since H1c (filter to File) dies.
- **HA1 (b), one direction:** no wrong image.
  - A Plain misreading needs a macro word in the run, which (a) already makes Unclear.
  - A plain reopening of an inline root is legal.
  - q3e is accepted with clang ok.
  - H1b survives on re-run, and is equivalent.

## Q4: class C

- A mover in one observer only (q4a) is accepted, clang ok.
- A hidden group holding the only mover (q4b) gives no edit.
- q4d, q4e and q4f refuse, then cure.
- q4d2 and q4g fail the cure loop (MF-D1).

## Q5: `header_bytes_plain` (ledger row 60)

- **Fail-closed:** yes. It only ever turns the set Unknown, and Unknown refuses on any event in the window.
- **Smallest:** it is not the smallest possible check. One keyed on `[`, `(`, `__attribute__` and `__declspec` would be smaller, but the whitelist is the safer choice.
  - It is the same predicate as WP-193's whitelist and should share code with it.
  - Its parentheses branch is untested (SF-D3).
- **Kiln record:** none makes it unnecessary today.
  - The only signal is the `parse_unknown_attribute` warning, which can be suppressed and carries no tokens.
  - The ledger's request (a record of dropped attribute specifiers, or the header's tokens) is the right way to remove it.

## Q6: the 7 survivors

- **K1:** survives by design.
- **K3b:** equivalent (N-D2).
- **R1c:** equivalent: argument tokens in the bytes need `(`, and arguments that come from bodies are already in the body identifier set.
- **R1f:** equivalent for copies.
- **R2c:** plausible.
- **H1b:** equivalent.
- **R4c:**
  - The claim is true today.
  - But `is_complete` also covers RESTORED (PCH) and IMPORTED (header units). Those would become an end-to-end test seam once Slip accepts such inputs.

## Q7: every refusal cures

- `directive`, `inline_mismatch` and `inline_reopening` all cure.
- `pin none` does not, because a pin exists that would cure it (MF-D1).
- The named user action is valid on its own: writing `inline` (`zz_d_q7_user_action_cures`) is accepted, clang ok.

## Second readers

- `expanded_kinds_around` and its `lex_starts` use are gone; the name survives only in a comment.
- The `_Pragma`/`__pragma` text match is gone.
- FR3 adds no byte reads beyond the two ledgered whitelists (rows 37 and 60).

## Finding-to-test table

| Finding | Probe | Permanent test to land |
|---|---|---|
| MF-D1 | q4g, q4d2 (`zz_d_q4_no_pin_path_needed`, `zz_d_q4_class_c`) | class C variants: the first round pins `legacy::v1::m()`, then converges with clang ok |
| SF-D1 | q2f2b | class D variant without `first`: refusal, then cure, clang ok |
| SF-D2 | q2mb | class D variant |
| SF-D3 | q2n | class D variant |
| SF-D4 | q4g | the same as MF-D1 |

## Mutant table

Killers are non-`zz` tests unless stated.

| Mutant | Killer |
|---|---|
| C1 | `class_d_rule_fails_closed` |
| C2 | `class_d_header_identifiers_redefined_refuse` |
| C4, R2e | `p04c_owned_inline_macro_gets_the_full_wrap_exactly` |
| K7c | `class_d_copied_header_means_the_same` |
| K7d | `class_d_copied_header_means_the_same`, `class_d_header_identifiers_redefined_refuse` |
| R1a, R1b, R1d, R1h, R1i | `class_d_header_identifiers_redefined_refuse` |
| R2b | `class_a_written_inline_one_predicate`, `inline_culprits_checks_every_answer` |
| H1a, H1c | `class_a_written_inline_one_predicate` |
| R3 | many, including the `class_c_*` tests |
| R1c, R1f, R2c, K3b | survive, as claimed |
| H1b | survives (first run's kill was the N-D3 flake) |
| D1 (own) | survives; `zz` q2f2b gives post ERR |
| D2 (own) | survives; `zz` q2mb gives post ERR |
| D5 (own) | survives; `zz` q2n gives post ERR |
| Q4a (own) | survives; `zz` q4g gives post ERR |
| A1 (own) | survives, likely equivalent |

## Regressions (unfiltered, all pass)

| Crate | Suite | Result |
|---|---|---|
| `slip_refactor` | `--lib` | 13 passed |
| | `relocate_blocks` | 23 passed |
| | `relocate_fold` | 37 passed, 1 ignored |
| | `relocate_render` | 91 passed |
| | `relocate_wraps` | 12 passed |
| | `relocate_wraps_fr1` | 15 passed |
| | `relocate_wraps_fr2` | 8 passed |
| | `relocate_wraps_fr3` | 4 passed |
| | `rename` | 82 passed, 2 ignored |
| `slip_reduce` | `fold` | 43 passed |
| | `pins` | 4 passed |
| `slip_model` | `pins` | 5 passed |
| | `migrate` | 7 passed |
| | `edits` | 54 passed |
| `slip_cli` | `pitfalls` | 21 passed |
| | `g1` | 12 passed, 1 ignored |