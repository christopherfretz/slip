**Verdict: FIX.** The production code is sound, but the SF1 relaxation lets the validator accept a fixture shape it should reject. That is the fourth wrong-answer class in your brief, and the mutants show a second gap next to it.

**Baseline** at `c73471632`, every suite green, run one at a time:

| Suite | Passed |
|---|---|
| `slip_digest --test rules` | 50 |
| `slip_reduce --lib` | 6 |
| `slip_reduce --test existing` | 15 |
| `slip_cli --test enumerate` | 15 |
| `slip_cli --test declare` | 47 |
| `slip_cli --test owned_lists` | 6 |
| `slip_cli --test verify_job` | 169 |
| `slip_cli --test pitfalls` | 21 |

## Wrong answers
**WA1. The new `-whole s` arm of `produced-space-member-stays` accepts a whole-listed space that receives a moved namespace.**
- **Bug class:** a validator relaxed past its documented claim. It never checks W3 (a moved space maps into `s` or one of its descendants), so a W3 mistake can be filed under this code. Before this PR, `-whole` was refused outright.
- **Where:** `crates/slip_digest/tests/rules.rs`, the `"-whole" =>` arm. It checks only that `s` is moved, in produced scope, and that its pre-image candidates stay. Nothing looks at what moves into the subtree.
- **Reproduction:** `cargo test -p slip_digest --test rules zz_172s2fu4_new -- --nocapture` at the probe commit. In all three cases below, rules are `legacy => :: acme` and `acme => :: modern`. Each hand list fails `case()`, because the moved-in entity is taken as existing. Yet the validator accepts each as `produced-space-member-stays`, and no other code does.

| Fixture | Hand list | What `case()` reports |
|---|---|---|
| `q1-whole-sub-receives-moved` | `acme::sub`, with `legacy::sub::q()` moving to `acme::sub::q()` | only in A: `legacy::sub::q()`; only in B: `acme::sub::q()` |
| `q1-whole-desc-receives` | `acme::mid`, whose descendant `acme::mid::sub` receives `legacy::mid::sub` | the same pattern, one level down |
| `q1-whole-acme-receives` | `acme`, where `acme` itself receives `legacy` | only in B: `acme::g()` |

- **Controls:** the correct member-wise lists (`-ok` fixtures) verify, and only `produced-space-member-stays` accepts them.
- **Fix:** in the `-whole` arm, reject when any space in `s`'s subtree (`s` included) has `m(n) != n` with `m(n)` a pre-image space. A stronger option is to reject when any post-image key under `s` maps to a different pre-image key.
- **Pin, required in a non-zz test:** add `q1-whole-sub-receives-moved` as a fixture with the correct hand list (`acme::sub::y()`). Then, in `wp172_item9_fixture_code_tie_rejects_wrong_codes`, build a `-whole acme::sub` diff on it and assert it is rejected. Do the same at depth 2 and for `-whole acme`.
- **Production is not affected.** The digest and CLI fail closed on these lists. Only the labelling of fixtures is wrong.

## Should fix
**SF1. Mutant R5 survives every non-zz test.** It turns off the `-whole` arm's check that all subtree candidates are in produced scope.
- **Bug class:** a load-bearing check with no test.
- The check matters. `q1-whole-reset-desc` has rules `legacy2 => acme::mid :: sub` and hand `acme::mid`, a wrong list (`legacy2::h()` is taken as existing).
  - With the check, no code accepts it.
  - With R5, `produced-space-member-stays` accepts it. Only my zz probe kills R5.
- Neon's reset tests put `-whole` on the reset space itself, which the `produced_scope(s)` check catches first.
- **Pin:** a non-zz fixture or synthetic diff with a reset descendant *below* a whole-listed `s`.

**SF2. Mutant R6 survives.** It drops the `cands.is_empty()` guard.
- `coverage_diffs` never emits `-whole` for a subtree with no candidates. It emits `-space` instead (`q1-whole-empty-sub` goes to `whole-namespace-empty`). So the guard is defensive.
- **Fix:** pin it with a synthetic `-whole` on an empty named moved space in the tie test, or delete the guard.

## Notes
**N1. The display name in limit 9 cannot be typed back.** The new text says `members <namespace>::(anonymous namespace)` is "its display name". But the review and stdout line prints `acme::(anonymous)` (`existing.rs:399`, which predates this PR, commit `0158dea52`). `declare` refuses that spelling: "no unit … named `acme::(anonymous)`".

## Questions
**1. SF1 shapes.**
- **Rejected, correctly:**
  - **`-extra-local` without full file coverage** (`q1-local-partial-files`): `s` is declared in `h.h` and `main.cpp`, and the hand list gives only `@ h.h`. There is no `-local`, so the pair check rejects it. `case()` also fails.
  - **`-extra-local` naming another candidate's file** (`q1-extra-local-other-cand-file`): `s @ h.h`, where `h.h` declares only `t`. The file check rejects it.
  - **`-whole` with a moving member reached only through an inline child** (`q1-whole-inline-child-moves`): rejected because that member does not stay.
  - **`-whole` on an empty subtree:** it is emitted as `-space`, so `whole-namespace-empty` takes it.
  - **`-whole` over a reset descendant** (`q1-whole-reset-desc`): rejected.
- **Accepted, correctly:** `q1-local-both-files`, `q1-whole-inline-child`, `q1-whole-inline-ns-itself` and `q1-whole-only-unnamed-child`.
- **Accepted wrongly:** the three WA1 shapes.
- **Matrix:** each fixture was run independently against all 14 codes, 38 × 14 = 532 pairs. Each fixture passes exactly its own code. No `same` fixture has diffs, and none passes any code.

**2. SF2 is sound.** Every byte-identical claim below was checked with `sha256`.

| Case | Opted in with | DECL vs hand `existing` | Verdict |
|---|---|---|---|
| One unnamed namespace per file, `h` in both TUs plus `ha` and `hb` | `members acme::(anonymous namespace)` (4 entries) | identical | verified |
| Nested: `members` on the outer unnamed namespace only | outer only | — | fails closed |
| Nested: both levels | outer and `…::(anonymous namespace)::(anonymous namespace)` | identical | verified |
| Nested: inner level plus hand `existing` for the outer | inner only | identical | verified |
| Header included by two TUs | `members acme::(anonymous namespace)` | identical | verified |
| Header plus an unnamed namespace in `a.cpp` with a moving `m`, using `unlisted` | `members acme::(anonymous namespace)` | identical | verified |

- **Without `unlisted`:** `m` is listed as existing, which is harmless (the rule still maps it). The verdict is still verified; only the DECL differs.
- **Limit 9 text:** true in every case, apart from N1.

**3. N2:** no. A zero count only means fewer `existing` entries, which can only fail closed.
- I also tested an unmoved produced space (`acme => modern` alone) with `members acme`. It prints `acme 0`, and the run verifies with `kept` alone. Hand `existing` is not needed there either.

**4. Production code:** only a `///` doc comment changes, in `crates/slip_reduce/src/existing.rs`. Everything else is tests, spec and docs.

**5. Mutants:** all 9 of neon's are killed by non-zz tests.

| Mutant | Result |
|---|---|
| R1 | killed by `wp172_item9_fixture_code_tie_rejects_wrong_codes` |
| M-SF1-extra-local | killed by the tie, matrix and enumerate tests |
| M-SF1-whole | killed by the tie, matrix and enumerate tests |
| M-SF1-Q2b-unpaired | killed by the tie test |
| M-SF1-local-wide-key | killed by the tie test |
| M-SF1-extra-local-file | killed by the tie test |
| M-SF1-extra-local-space | killed by the tie test |
| M-SF1-whole-stays | killed by the tie test |
| M-SF1-whole-anon | killed by the tie test |
| **R5: subtree produced-scope check off** | **SURVIVED (SF1)**; my zz probe kills it |
| **R6: empty-candidates guard off** | **SURVIVED (SF2)** |
| R7: the N2 count includes unlisted and produced members | killed by `slip_reduce` `existing` (`wp172_round4_n2_moved_overridden_zero_entries` and two others) |
| R8: `members` also overrides the produced children | killed by the same `slip_reduce` tests |

The previous review's findings are all pinned by non-zz tests:
- SF1: the new fixtures and the tie test.
- SF2: `wp172_round4_sf2_unnamed_ns_in_produced_scope_and_n2_zero_entries`.
- N1: R1 is killed.
- N2: the `slip_reduce` and `enumerate` tests.

**6. Merge state:** PR #61 (`8fc865560`) has the same merge-base, `8ad9f5099`. They share three files: `crates/slip_cli/tests/enumerate.rs`, `crates/slip_digest/tests/rules.rs` and `spec/verify.md`. `git merge-tree` merges them cleanly.
- The semantic risk is that #61 moves the Kiln pin and changes `slip_digest/src/owned_lists.rs` and `keys.rs`. Those decide the keys and lists behind the new `new-psms-*` fixtures and the round-4 enumerate test. Run the full gate on `main` after both merges.

**Probe commit:** `f9bb59b62`, on top of `c55a95097`, in `/Volumes/AgentWork/slip-helper/slip/.worktrees/review-172s2fu4`, not pushed.
- Test module and fixtures: `crates/slip_digest/tests/zz_172s2fu4/`.
- Scripts and logs: `zz_172s2fu4_probes/`.
- Scratch copies: `/Volumes/AgentWork/slip-helper/.build/review-172/s2fu4/`.

The test root `/build/slip-helper/zz-review172s2fu4` has been removed.