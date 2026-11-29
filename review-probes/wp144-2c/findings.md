I found no wrong answer in WP-144 PR 2c: nothing gave a wrong `verified`, no key changed, and no input failed open. I found two must-fix over-refusals, three should-fix items and several notes. Writing `/Volumes/AgentWork/slip-helper/.build/review-144/2c/findings.md` was refused by the harness, so the whole text is here.

`git status --short` in the worktree is empty at the end (no `kiln` line either). The `zz_` probes are deleted, with copies in `/Volumes/AgentWork/slip-helper/.build/review-144/2c/`.

Base runs on `61e9c85a` all pass:
- `declare`: 43/43
- `records`: 14/14
- `slip_digest` lib `records::tests`: 6/6
- `rules` (the `rules` fixture runner plus `wp144_*`): 8/8

No run hit status 137 and `capped-run` killed nothing.

## Wrong-answer
None.

## Must-fix

**MF1. P5's `KeyKind::Field` clause refuses entities the walk asks about** (`crates/slip_cli/src/declare.rs:862`, `|| k.kind == KeyKind::Field`).
- The members of an anonymous union at namespace scope (`namespace acme { static union { int au; int bu; }; }`) have key kind `Field`, but their key's parent is `acme`. The walk asks `existing_res` about them on their own.
- Reproduction (`zz_p5_anon_union`, `zz2.log`), with `relocate legacy => :: acme` in every case:
  - Listing everything declare allows (`acme::a()`, the union class, the union object) leaves 4 findings: removed and added `acme::au` and `acme::bu`.
  - `existing acme::au` is refused with "is not a direct member of a namespace", which is untrue.
  - Forcing `acme::au` and `acme::bu` into `existing` past declare gives EQUAL, with every entry used.
  - Listing `acme` whole is refused, so no declaration that declare accepts can verify this.
- Mutant R6 (drop the clause) survives, so the clause is untested. Class fields are already refused by the parent-kind check.
- Fix: drop the clause and add this fixture.

**MF2. The `to_parent` half of S-A over-refuses** (`declare.rs:707`, `under(r.to_parent)`; also `spec/verify.md:819-820`).
- A rule's `to_parent` only says where the pre-image entity was. Its post-image entity sits at the rule's target, which the target half already covers. Nothing moves into the listed namespace.
- Reproduction (`zz_s_a`, `zz1.log`):
  - SA5: `relocate legacy => :: acme`, `relocate acme::newlib::old => :: moved`, `existing acme::newlib` is refused at line 3.
    - Forced past declare, it verifies EQUAL.
    - Without the `existing` line there are 6 findings.
    - The only other way out is listing every member, which is limit 7.
  - SA5b, the PR's own pinned case (`tests/declare.rs:1609`: `relocate legacy => :: other`, `relocate acme::old => :: moved`, `existing acme`), also verifies EQUAL when forced.
- The supervisor's PR 2c item asked for this ("or a parent on its `to_parent` chain"), so the coordinator should rule on it. The refusal message ("matched by or encloses a `relocate` rule") is also wrong for this case.

## Should-fix

**SF1. P5 still accepts entities the walk never asks about** (`declare.rs:860`: `Parent::Root | Parent::CLinkage | Parent::Builtin => false`).
- In `zz_p5`, these were all accepted and then went unused (`existing_use` empty):
  - `existing glob()` (key parent `Root`);
  - `existing <order>`;
  - `existing acme::cf()` (`extern "C"`, key parent `CLinkage`).
- `key_namespace` returns `None` for these scopes. §2.1 says C-linkage entities are not asked, and the new §2.3 wording ("whose key's parent is not a namespace") covers `c_linkage`.
- It fails closed: each shows up as an unused entry with 0 observers.

**SF2. `counterfactual_oracle_toggles_beyond_16` does not test what the handback says** (`crates/slip_digest/src/records.rs`, test at about line 907).
- Mutant R11 (put `.take(16)` back) survives, as does R12 (drop the "all except" loop).
- The stripped cause on `acme_18` is caught by the "all existing" counterfactual before any single toggle runs. Removing the cap is therefore unpinned.

**SF3. The `KEY_CYCLE` override is only reached through a synthetic test.**
- Mutants R8 and R9 (`owned.rs:482` and `:556`) are killed only by `counterfactual_oracle_toggles_key_cycle`, which seeds `in_progress` by hand. Every `rules` fixture passes under both.
- So no fixture produces a real `KEY_CYCLE` abort in `listed_res` or `existing_res`.

## Notes

**N1. Oracle cost** (Q4a). The run makes 2A+2 fresh walks (A = aborted entities, when A > 2). Each one collects, numbers, builds `ns_table` and re-keys every memoised entry, so the cost grows as O(A·N).
- Measured by `zz_oracle_scale` (`zz3.log`), debug build, against a no-rule baseline:

  | Aborted namespaces | `key_agreement` | No-rule baseline |
  |---|---|---|
  | 8 | 70 ms | 9 ms |
  | 16 | 225 ms | – |
  | 32 | 0.8 s | – |
  | 64 | 3.0 s | – |
  | 128 | 11.6 s | 137 ms |

- That is quadratic: about 12 minutes at 1,000 aborts on this shape, and hours on a real translation unit.
- Today it runs only in tests: `key_agreement` is called only from `crates/slip_digest/tests/rules.rs`.

**N2. Oracle state** (Q4b). The `aborted` set is the union of `cf_none` and `cf_all` hits only. Hits that appear only under a single toggle are never toggled, and mutant R10 (drop the union) survives.
- No toggle state reaches a real key, in release or in tests. `probe_override` is written only at `records.rs:434`, inside fresh `Walk`s, and is `None` in every production walk.

**N3. No key changes without an `existing` list** (Q4c).
- `listed_res` and `existing_res` return early when the lists are empty, before any new branch.
- The only other change in `owned.rs` is two fields made `pub(crate)`.
- The PR changes no `expect.txt`, and the base `rules` run passes on every fixture.

**N4. S-A redundancy and test gaps.**
- The target-parent check, the `r.parent` check and the `probe_id` comparison overlap. R1, R2 and R4 each survive because another path covers them.
- No test lists a namespace whose parent chain a rule maps (for example SA4: `legacy => :: acme`, then a rule into `acme::newlib`, with `existing acme::newlib`). My probe of SA4 is refused correctly on HEAD.
- R3 (climb `post` only) survives: no test has a chain present only in the pre-images.

**N5. S-A cases that were refused correctly** (Q1), in both line orders where tried:
- an inline namespace on the target chain (SA1);
- a nested target `acme::inner :: x` that exists only in the post-image (SA3);
- two rules where only the second lies under the listed namespace (SA4);
- a rename inside the listed namespace (SA8).

These were accepted and verify EQUAL, so there is no over-refusal:
- `existing acme::newlib` with `relocate legacy => :: acme` (SA7, both line orders);
- the sibling case `relocate legacy => acme :: inner` (SA7b);
- an inline namespace listed whole (SA7c).

**N6. A listed namespace below a rule's target can still receive moved members** (SA6).
- With `legacy::newlib` in the pre-images, `relocate legacy => :: acme` with `existing acme::newlib` is accepted and gives 4 findings.
- The ruling makes this a verify-time finding (`whole-namespace-receives-moved`). Declare could warn when the mapped probe is a pre-image namespace, but not refuse: if every member is `kept`, nothing is received.

**N7. A relocate to a namespace alias** (SA2). `relocate legacy => al :: inner` with `namespace al = acme;` is accepted, and the rule never matches (5 findings). This predates the PR.

**N8. One S-B ordering case** (Q5). `existing acme::a()` / `relocate nothing::f => acme :: f` reports line 2 (`NoUnit`). `relocate_ns_failed = true` at `declare.rs:948` hides line 1's "existing without a namespace rule", which holds whatever line 2 was meant to be. It fails closed.
- Every other order I tried gives the earliest line: P5, Duplicate and every `finish_existing` refusal. `created` and `kept` come last, as §2.3 says.

**N9. P5 otherwise holds** (Q2).
- Refused: a nested class's member, a member template, a static data member, enumerators of scoped enumerations in a class and at namespace scope, unscoped enumerators (their key's parent is the enumeration), a class alias, a friend declaration, `X<int>`.
- Accepted: namespace-scope enumerations, aliases, typedefs, a concept, a variable template, a class template, the anonymous union's class and object, `acme::C`.

**N10. S-C holds** (Q3). With three pre-images (local, program-wide, local) in 5 observer orders and both line orders, every case is refused with the true message.

## Mutation table
K = killed, S = survived. Logs are in `/Volumes/AgentWork/slip-helper/.build/review-144/2c/mut/`.

| # | Mutant | Result | Killed by / reason |
|---|---|---|---|
| I-1b | drop `to_parent` check | K | `declare.rs:1611` |
| I-3 | S-C check off | K | `declare.rs:1646` |
| I-5 | D10, first record only | K | `declare.rs:1667` |
| I-8 | P5 off | K | `declare.rs:1678` |
| I-7a | D13, no `files.clear()` on a missing buffer | K | `tests/records.rs:376` |
| I-4 (fr2's K) | `ns_refs.rs` `n_cause` filtered | K | `rules` `wp144_probe_abort_deep_namespace_listed` |
| R1 | drop target-parents check | S | equivalent (`r.parent` covers it) |
| R2 | drop `probe_id` comparison | S | redundant; mapped-chain case untested |
| R3 | climb `post` only | S | test gap; fails closed |
| R4 | drop `under(r.parent)` | S | redundant with R1's path |
| R5 | refuse only `Class` parents | S | gap: no enumerator or other non-class parent test |
| R6 | drop `Field` clause | S | the clause is wrong (MF1) |
| R7 | S-C dispatch on first record | K | `declare.rs:1659` |
| R8 | `listed_res` cycle ignores the flip | K | lib test only (SF3) |
| R9 | `existing_res` cycle override off | K | lib test only (SF3) |
| R10 | drop `cf_all` hits from the union | S | untested |
| R11 | put `.take(16)` back | S | SF2 |
| R12 | drop the "all except" loop | S | SF2 |

## Handback claims
- **"11/11 killed": confirmed for the 6 I re-ran** (1b, 3, 4, 5, 7a, 8). That includes fr2's K, which survived the 2b review and is now killed.
- **S-A, "still accepts sibling and unrelated namespaces": true.** But the `to_parent` half over-refuses (MF2).
- **P5: partly refuted.** The `Field` clause over-refuses (MF1), and `Root` and `CLinkage` parents get through (SF1).
- **S-C: true.**
- **D10 and D13: confirmed.** I did not re-run D11.
- **The oracle:**
  - "Toggles `KEY_CYCLE`" is true, but only a synthetic test reaches it (SF3).
  - "Verifying beyond 16 / 18 aborted entities" is refuted (SF2).
  - "No cap" is true, but the cost is quadratic (N1).
- **P6 and the wording fix: true.** "Only on `unverifiable`" now appears only inside the handback's own quotes.
- **"Green ci": not re-run** (no full gate, per the brief). The narrow base runs pass.

Copies of the probes, the mutants, the runner and all the logs (`zz_rev2c.rs`, `zz_oracle_scale.rs`, `mutants2c.py`, `runmut2c.py`, `runmut.log`, `zz1.log` to `zz3.log`, `mut/`) are in `/Volumes/AgentWork/slip-helper/.build/review-144/2c/`.