# WP-193 review (M4-M1a: block dispositions and renames, pin sets, the case driver). PR #54, head `5ac3434ea`

I reviewed head `5ac3434ea`. No newer head existed, and 175's `bb5542b31` is not merged into it.

## Verdict
**Do not merge as trusted base yet.** Four of the wrong answers below are this package's own and need fixing (W1 to W4). A fifth (W5) belongs to WP-195 but needs a case before merge.

The rest is sound:
- All 7 narrow suites asked for in Q7 are green.
- Neon's claim on the six waiting cases holds: the only diffs are R3's external qualifiers.
- All 6 of neon's mutants are killed. 7 of my 8 are killed by non-`zz` tests.
- The reader guards match `spec/migrate.md` §8.2.
- Every basis lookup I found is recorded as consulted.

Each fix below is local to `relocate/blocks.rs`. W1 also needs a ruling on WP-175 (see W1).

## Wrong answers

**W1. A block read under two views is renamed and breaks the other view's TU.**
- Tree:
  - `x.h`: `namespace legacy {\ninline int f() { return 1; }\n}\n`
  - `a.cpp`: `#include "x.h"\nint ua() { return 0; }\n`
  - `b.cpp`: `namespace other {\n#include "x.h"\n}\nint ub() { return other::legacy::f(); }\n`
  - Rule `legacy` → `acme`, no stays.
- Observers: `a.cpp` and `b.cpp`.
- The basis is correct: block x.h@0 is `AllMovers` with `refusals = [IncludeSplit 0..49, pins {legacy::f()}]` (fold, 09 §5.3).
- `blocks.rs` never reads `decision.refusals` (443–456). So `a.cpp` writes the rename, and `b.cpp` writes nothing at that token: its opening is under `other`, not the rule root. The edit set is Accepted.
- Post-image: x.h becomes `namespace acme {`. `clang++-19 -std=c++20` fails with `b.cpp:4:26: error: no member named 'legacy' in namespace 'other'`.
- **Fix:** in `plan_blocks`, when `needs_rename` is true, write each block-level `decision.refusals` entry (`lo == open_offset`) as a `refuse` with that entry's pins, at the opening's anchor. Add the p08 tree as a test.
- **Complication, needs a 175 ruling first:** the fold's N3 also records `MacroBody` for owned-macro `AllMovers` blocks (p05). That contradicts 09 §9.3 row 1 and 193's own `move_owned_macro_block_name_votes`. Honouring `decision.refusals` naively would refuse every owned-macro block.

**W2. A multi-component `--to` gives an ill-formed opening.**
- Tree: `a.cpp`: `inline namespace legacy {\ninline int f() { return 1; }\n}\nnamespace [[deprecated]] legacy {\ninline int g() { return 2; }\n}\n`, rule `legacy` → `acme::v2`.
- Post-image: `inline namespace acme::v2 {`, which clang rejects with "nested namespace definition cannot be 'inline'". `namespace [[deprecated]] acme::v2 {` is rejected with "an attribute list cannot appear here" (attributes on a nested namespace definition).
- The state is "verified".
- Cause: `blocks.rs:401-405` writes `Piece::Literal(new_tail.join("::"))` whatever the opening looks like. This is also string-built code, against the project rule.
- **Fix:** for a multi-component tail, refuse inline and attributed openings with a named reason and pin set none, or write the nested form `namespace acme { inline namespace v2 {` with a matching close. Otherwise reject multi-component `to` at rule parse until a wrap package exists. Add a test for each.

**W3. A root whose close brace is in another file, with its movers only in a nested namespace, is silently not migrated.**
- Tree:
  - `a.cpp`: `namespace legacy {\nnamespace sub {\ninline int m() { return 1; }\n}\n#include "close.h"\nint after() { return 0; }\n`
  - `close.h`: `}\n`
- Result: state Refused with cause `NoEdit` only. There is no site refusal and no pin, and `legacy::sub::m()` does not move.
- p09 and p09b fail closed with `unit_unknown` because there the unit is a direct member of the root. Nesting it slips past that mirror check.
- Cause: `blocks.rs:443-445`, `let Some(decision) = basis.block_decision(..)? else { continue; };`. An owned opening under the rule root with no decision is skipped without a word.
- **Fix:** in 193, make that `else` an error (fail closed) or a `refuse(include_split)` pinning the subtree's movers, which is the "opening the facts do not record" clause of 09 §5.3. In 175, extend the extract's `unit_unknown` check to units in nested openings under an unrecorded root.

**W4. A read-only `#define` name with a skipped group at member level: the pin set does not cure, and the run never converges.**
- Tree (p18):
  - `dep/n.h` (read-only): `#define NSNAME legacy`
  - `h.h`: `namespace NSNAME {\n#ifdef A\ninline int s() { return 0; }\n#else\ninline int m() { return 1; }\n#endif\n}\n`
  - `a.cpp`: `#include "h.h"`, observed with `-DA` and without.
  - `stay legacy::s()`.
- Round 1: `refuse(macro_body) h.h:3:11 pin legacy::m()`.
- Round 2, with m pinned as well: `refuse(macro_body) h.h:3:11 pin none`. Staying m does not cure it, and the `--pin` run stops.
- The same happens:
  - with one observer and an unobserved `#ifdef NEVER` group (p11c);
  - with a trailing `#ifdef A s` and only m (p20c, `pin none` at once).
- Without the skipped group, staying does cure it: p20a gives no refusal. So does the read-only BEGIN-macro form (p20b), because there the fold's MF-E1 keep-whole applies.
- Cause:
  - The fold makes the block `Mixed` because of the skipped group (`fold.rs:1094-1097`). In p18 both groups are parsed by some observer, so that is over-conservative too.
  - `blocks.rs:538-553` then refuses the read-only name with `mover_keys` = ∅. This bypasses 09 §5.3 "a refusal pins something", which says such a root is kept whole (M2).
- Also, observer `-DA`'s pin none is absorbed by `{m}` in the union (Q2).
- **Fix:** in `blocks.rs`, when the block-name refusal's local `mover_keys` is empty, write `keep` instead. That is safe: the name is not edited, an observer that sees movers still refuses with them, and refuse wins on join. Or move the read-only-name refusal into the fold so MF-E1 covers it. Separately, 175 should not treat a skipped group as unknown when another observer parsed it. Add p18, p11c and p20c as tests.

**W5. An owned `#define NSNAME legacy` is renamed while also used as a qualifier for a stayer (p06c).**
- Tree:
  - `n.h`: `#define NSNAME legacy`
  - `a.cpp`: `namespace NSNAME { inline int m()... }`
  - `b.cpp`: `namespace legacy { inline int s()... }` and `int ub() { return NSNAME::s(); }`
  - `stay legacy::s()`.
- Post-image: `#define NSNAME acme`, and b.cpp fails with "use of undeclared identifier 'acme'". The state is "verified".
- The keep vote that would contest this comes from the qualifier rule (WP-195), so it is not 193's code. But nothing records the case.
- **Fix:** add it to `tests/transform/migrate/INDEX.md`, assigned to 195 (expected `refuse(contested)`).

## Must-fix
1. W1: `crates/slip_refactor/src/relocate/blocks.rs:443-456`, plus the 175 ruling on N3 for owned macros.
2. W2: `blocks.rs:401-405`.
3. W3: `blocks.rs:443-445`, plus the 175 extract check.
4. W4: `blocks.rs:538-553`.

## Should-fix
1. **p05b, an over-refusal.**
   - Tree: one owned `BEGIN_NS` with one all-mover block and one all-stayer block in a TU.
   - Result: `refuse(contested) … pin none`.
   - 09 §9.3 row 1 wants the stayer block voted rename and wrapped whole. That is not decidable per unit without a macro-level fact, so it is a STOP case neon should have raised.
   - Common: every libc++ consumer of `_LIBCPP_BEGIN_NAMESPACE_STD`, and LLVM's `LLVM_BEGIN_*`-style macros, are this shape once one block holds a stayer.
2. **M12 survives.** No test checks the pin set of a refused block whose movers sit only in a nested namespace. p19 (`OPEN(legacy)\nnamespace sub { m }`) correctly gives `pin legacy::sub::m()`. Add it to `relocate_blocks.rs`.
3. **Drop of unselected subjects has no test.** `slip_reduce/tests/pins.rs` has 2 tests, and neither drops an unselected subject's refusal. Add one.
4. **Pin-set union semantics need a spec ruling** (`slip_reduce/src/records.rs:187`, `spec/migrate.md` §8.3). `Some([]) ∪ Some([k]) = Some([k])`.
   - For block refusals an empty set means "no movers in my view", which is an identity for the union.
   - For `operator_unknown` and R5 it means "incurable", which should absorb.
   - The format cannot tell the two apart. Distinguish them, or require block refusals never to emit empty sets (the W4 fix does that).
5. **`move_mixed_block_header_renamed`** (`relocate_blocks.rs:343`) asserts, as a pass under "verified", a post-image whose renamed block holds a stayer. That is a wrong answer by the brief, staged until the wrap package lands. Make it a waiting case (xfail on WP-194) rather than a passing expectation.
6. **Reader gaps (Q3):**
   - A pin key that is not one of the shard's subjects is accepted. Add the rule "each pin ∈ `edits` subjects" to `formats/pins.rs:76` and `:125`, and to §8.2.
   - A migration shard with `refuse` claims and no section 44 at all is accepted. `shard.rs:285` validates only when the section is present. Guard it when the shard carries migration sections (41).

## Notes
- The owned-macro-body vote is labelled `tiers::T1` (`blocks.rs:512-531`) although it is a tier-2 token. The comment says this keeps the §4.7 guard ("replace/keep tiers 0 and 1 only"). Better to state it in `spec/edits.md` §4.7 than to mislabel the tier.
- **p14, an over-refusal.**
  - Tree: `#define OPEN(N) namespace N {\nOPEN(legacy)`.
  - Result: `refuse(crossing) a.cpp:2:1 pin legacy::m()`.
  - Why: the name is an argument file token, and 09 §9.1 and M1 read differently here.
  - Rare in LLVM and libc++.
- **p07:** an owned header also included by a read-only main TU comes out `AllStayers`. That looks consistent with the migration facts, but 175 should confirm it.
- **Counters:** `m4.m1a.*` are named in the handback, but nothing defines them beyond the names.
- **Driver text:** it renders an absent pin set as `pin none`. That matches 09 §11.2's text form, but `--format json` should keep the two distinct.

## Answers
**Q1.** M1, M2, M5 and M6 match 09 §5.1 apart from W1 to W5. Every post-image not named in W1 to W5 compiles cleanly with clang++-19 `-std=c++20 -fsyntax-only`. I did not link, since all are inline-only.

| Case | Probe | Result |
|---|---|---|
| Mixed in one config | p01 | OK |
| Reopened in two headers | p02 | OK: h1 renamed, h2 kept |
| Nested form `legacy::detail` | p03 | OK |
| Nested form, rule from `llvm::legacy` | p13 | OK |
| Inline namespace | p04 | OK |
| Inline or attributed, `--to acme::v2` | p04b | **W2** |
| `extern "C"` inside | waiting case | only R3's qualifiers left |
| `extern "C++"`, attributed opening | p15 | OK |
| Unnamed inside | `move-unnamed-inside` | only R3's qualifiers left |
| Owned macro, two blocks in one TU | p05 | OK, a single edit |
| Owned macro, two levels | p16 | OK |
| Owned macro, mover block and stayer block | p05b | over-refusal (should-fix 1) |
| Read-only BEGIN macro | p17 | pin `legacy::m()`, cures (p20b) |
| Owned `#define` name | p06 | OK, `#define NSNAME acme` |
| Read-only `#define` name | p06b | pin `legacy::m()`, cures (p20a) |
| `#define` name also used as qualifier | p06c | **W5** |
| `#define` name with skipped group | p11c, p18, p20c | **W4** |
| Header owned by one observer, read-only for another | p07 | `AllStayers` (note) |
| Same header under two views | p08 | **W1** |
| Braces in two files | p09, p09b | fail closed, `unit_unknown` (good) |
| Root closed in another file, mover nested | p09c | **W3** |

**Q2.**
- Two units both need to stay: p10 gives `pin legacy::m1(), legacy::m2()` across configs. Correct.
- The cure is in another TU or configuration: p17 pins `m` and not the stayer `s`, and the cure is checked in p20b.
- Observers disagree: p12 refuses with pin `m`, and pinning it cures.
- A stayer already in the block is never pinned.
- The `EDTS` 3 union is per site (M8 killed). `pin none` and absent are distinct in reduce (M7 and M13 killed).
- Yes, a union can produce a set that cures nothing: p18 (W4, and should-fix 4).
- The unselected drop is implemented in `outcome.rs` but untested (should-fix 3).

**Q3.** I did not run a fuzz harness; these answers come from reading the guards and neon's 580-line `slip_model/tests/pins.rs`, plus mutant M9.

| Brief's case | Refused? |
|---|---|
| Unsorted or duplicate sites | yes (strict order) |
| Empty list | yes |
| Unknown tag | yes (`dec_pin_site`) |
| Section 44 without `edits`, or with a failure | yes |
| Pin entry with no refusal, in the shard or in `EDTS` 3 | yes |
| Refusal with no pin entry, section present | yes (count check) |
| Refusal with no pin entry, section absent | no (should-fix 6) |
| Key that is not a mover | no guard (should-fix 6) |

Registration in `spec/model.md` §8 is done (table row 611, allocation sentence 646–650, ordering 665–687). Counters are not registered beyond their names.

**Q4.**
- The driver does run all six steps: round-0 `extract_facts_from_digest` → fold → `plan_unit` → `verify_basis` → reduce → `slip_apply::build`.
- The consulted list is checked (N6 killed).
- It plans one round only and does not iterate pin rounds; I simulated round 2 by adding the pins as stays. M4-C1's `--pin` loop is therefore untested, and W4 is exactly the bug that would show there.
- The six waiting cases differ only in R3's external qualifiers:

| Case | Remaining diff |
|---|---|
| `move-all-stayers-untouched` | `legacy::m()` |
| `move-block-renamed` | `legacy::sub::f()`, `legacy::g()` |
| `move-extern-c-inside` | `legacy::c_entry` twice |
| `move-nested-form` | `legacy::a::b::f()` |
| `move-out-of-line-qualifier` | `legacy::C::f`, `legacy::C::Inner`, two `static_assert`s |
| `move-unnamed-inside` | `legacy::use()` |

- `move-braces-from-macro-refused` passes.
- No xfail hides a different failure.

**Q5.** I found no unrecorded lookup. `block_decision` records negative lookups too. `is_stay` is called for every unit in the subtree (N5 and N6 killed). The silent `continue` in W3 does record its negative lookup; the problem there is what it does next, not the lookup.

**Q6.** Mutation table. N1 to N6 are neon's 6, re-created from its handback; M7 to M14 are mine.

| Mutant | Change | Killed by |
|---|---|---|
| N1 | Mixed not renamed | crossing…, `move_mixed_block_header_renamed`, readonly_macro… |
| N2 | AllStayers renamed | `move_all_stayers_untouched`, `driver_runs_assigned_cases`, owned_macro… |
| N3 | nested openings renamed | 6 tests (`move_nested_form`, `move_block_renamed`, …) |
| N4 | pin set dropped | braces…, crossing…, readonly…, driver |
| N5 | stayers included in movers | crossing…, mixed…, readonly… |
| N6 | negative stay lookups not recorded | `move_basis_lookups_recorded_as_consulted` |
| M7 | union drops `pin none` | `reduce_unions_pin_sets_across_observers_and_preserves_pin_none` |
| M8 | first observer's set taken | same |
| M9 | reader accepts unsorted sites | `section_44_reader_guards_every_field`, `edts_section_3_reader_guards_every_field` |
| M10 | read-only macro body renamed | braces…, readonly…, driver |
| M11 | rename keyed on the local view | `move_block_renamed` |
| **M12** | **no recursion into nested namespaces for movers** | **SURVIVED** (should-fix 2) |
| M13 | `pin none` read as absent in pass1 | `reduce_unions…` |
| M14 | anchor fallback before the invocation | braces…, crossing…, readonly…, driver |

**Q7.** All green:

| Suite | Tests passed |
|---|---|
| `slip_refactor --test relocate_blocks` | 16 |
| `slip_refactor --test relocate_fold` | 36 (+1 ignored) |
| `slip_refactor --test relocate_render` | 41 |
| `slip_reduce --test fold` | 41 |
| `slip_model --test pins` | 4 |
| `slip_model --test migrate` | 6 |
| `slip_reduce --lib` | 6 |
| `slip_reduce --test pins` | 2 |
| `slip_cli --test pitfalls` | 21 |

- The brief's `slip_refactor --test fold` does not exist, so I ran `slip_reduce --test fold`.
- The flaky `counterfactual_oracle_*` did not fail.

## Kiln findings
None.

## Cleanup
- The worktree is removed. `git worktree remove` refused because of the submodule, so I used `--force` after `git status` showed it clean.
- `/build/slip-helper/zz-193` is removed. The build cache `/build/slip-helper/target-rev-193` is still there.
- The probe file, logs, mutation scripts and post-images are in `/Volumes/AgentWork/slip-helper/.build/review-193/` (`zz_rev193.rs`, `probes1.log` to `probes3.log`, `mut/`, `post/`).