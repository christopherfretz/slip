The re-check found no wrong answer. Writing `/Volumes/AgentWork/slip-helper/.build/review-172/b/findings.md` was refused, so the whole text is here.

Every item from the first review is closed except three notes left open on purpose. The lists are still inert. The hidden-friend exclusion gives the right lists on every shape I tried.

The finding that matters is in WP-144's `existing_res`, the trusted-base part of this round:
- The change is good. It turns a refusal into a pass for a moved class template with hidden friends.
- No shipped test pins it.
- The landing record explains it wrongly: there was no acceptance on main to close.
- Two over-refusals are still open. Each fails closed, and I prototyped a fix for each.

## wrong-answer

None.

## must-fix

**M1. The `existing_res` change in the trusted base is not pinned by any test, and the landing record gives the wrong reason for it.**

- **Where:**
  - `crates/slip_digest/src/owned.rs:595-596` (`else if self.candidate_namespace(e).is_none() { (false, n_cause) }`);
  - `spec/landed/exec/WP-172.md:322` ("Check 1 ... YES — WP-144's `existing_res` had the exact same per-entity hole");
  - `crates/slip_digest/tests/owned_lists.rs:517`.
- **On main there was no acceptance to close.**
  - My probe `zz_neon.rs` is neon's own scenario: `acme::S<T>` with hidden friend `hf`, a rule `acme => legacy`, and `Declared.existing = {S, si, use, hf(S<int>)}`.
  - On main 7bf430e5, `hf_used=false`, `tu_equal=false`, and every unit touching `hf` is indeterminate with `Unaccounted("existing/probe")`.
  - The cause is that `probe_u(hf)` re-enters `existing_res(hf)` and gets KEY_CYCLE (see S2 for the backtrace). So main never accepted a per-entity `existing` that names an instantiated friend; it failed closed.
  - Neon's assertion at `tests/owned_lists.rs:517` therefore passes on main unchanged. The table entry "FR1-Addendum-existing killed" is killed only because the same mutation also changes the lists.
- **What the change really does.** It fixes an over-refusal on main.
  - Probe fixture `rules/existing/zz_hf_g`: `legacy::S<T>`, which has hidden friends `hf` and `operator==`, moves into `acme`, beside the existing `acme::x()`. `existing.txt` = `acme::x()`.
  - On main the friends' units are indeterminate (`existing/probe`). At the head the fixture verifies (`use 1 via 1 direct 0`).
  - This is the common migration shape: a moved class template with hidden friends next to code that was already in the target.
- **Two mutants survive every shipped test** (owned_lists, inert, rules, map and the lib's `owned_lists::` tests):
  - Q2: delete the new branch, which is main's behaviour.
  - Q8: make the branch return `(true, None)`, so every instantiated friend counts as existing.
  - `zz_hf_g` kills both: Q2 is indeterminate, and Q8 differs (the friends of a moved template are wrongly kept in `acme`).
- **Fix:**
  - Ship `zz_hf_g` as a `rules/existing/` fixture. Its inputs are in `probes/rules_existing/zz_hf_g/`; expect `use 1 via 1 direct 0`.
  - Correct "Check 1" in `spec/landed/exec/WP-172.md` §6: main failed closed (indeterminate, `existing/probe`). The branch makes an instantiated friend of a moved template mapped and verifiable, and it closes no acceptance.

## should-fix

**S1. Hidden friends of an existing class template in a shared target namespace can never be existing, so every observer that instantiates one fails closed.**

- **Probe fixtures:**
  - `zz_hf_a`: `acme::S<T>` with `hf` and `operator==`; `existing.txt` = `acme::S`, `acme::si`; `legacy::g` moves into `acme`.
  - `zz_hf_b`: as `zz_hf_a`, with the instances `acme::hf(acme::S<int>)` and `acme::operator==(...)` listed too.
  - `zz_hf_f`: a friend function template `template <class U> friend int tf(S, U)`.
- **Head:** all three are mismatches (`only in A/B: acme::hf(acme::S<int>)`, `differs: u()`). The friend is mapped, so it is keyed under the mapped view of `acme`, which is `legacy`.
- **Main:** all three are indeterminate (`existing/probe`). So this is not a regression.
- **Why it matters for Stage 2:**
  - On main, `zz_hf_b` was only blocked by the probe cycle (S2). With S2 fixed and the new branch removed (my prototype E2), `zz_hf_b` verifies.
  - At the head no per-entity list can cover an instantiated friend, and Stage 2's enumeration will not list them anyway (they are excluded from the lists).
  - So in the namespace-migration case (a shared target, existing owned templates with hidden friends, as in LLVM's `iterator_facade_base` and `DenseMapIterator`), every observer that instantiates such a template fails closed unless the whole namespace is listed.
- **Fix (prototype E3, in `e1-e3-prototype.diff`):** in `existing_res`, an all-instantiated entity is existing iff every class template whose instantiation declared it is existing:

```rust
} else if self.candidate_namespace(e).is_none() {
    let chain = self.chain(e);
    let mut all = !chain.is_empty();
    let mut cause = n_cause;
    for d in chain {
        let t = self.ast.decls.lexical_ctx(d).and_then(|c| self.ast.spec_info(c)).map(|(_, si)| si.template);
        let Some(t) = t else { all = false; break };
        let (ex, c) = self.existing_res(t);
        if !ex { all = false; cause = cause.or(c); break; }
    }
    if all { (true, None) } else { (false, cause) }
```

- **Prototype results:** with S2's one-line change (E1) added:
  - all nine `zz_hf_*` fixtures verify;
  - `rules` 21/21, `records` 14/14, `inert` 8/8, and `owned_lists` 8 shipped tests pass (the two failures were my own probes);
  - neon's scenario gives `tu_equal=true` with the list `{S, si, use}`.
- **Prototype limit:** a friend of a member class of an instantiation (`Outer<int>::Inner`) has no `spec_info`, so it stays mapped, which fails closed. The real fix should climb to the enclosing specialisation.
- **The spec also needs a line for this:** `verify.md` §2.1 and `digest.md`'s ownership paragraph.

**S2. A friend of a class template that is redeclared at namespace scope is refused on both trees (`existing/probe`), although it is a kept candidate and is in the lists. This predates the round, in WP-144.**

- **Probe fixtures:**
  - `zz_hf_c`: `friend int hf(S) {...}`, then `int hf(S<int>);` after the class.
  - `zz_hf_d`: the declaration comes before the class.
  - In both, `existing.txt` = `acme::S`, `acme::si`, `acme::hf(acme::S<int>)`.
- **Result:** indeterminate on side B on both main and head. P3 confirms the key is in the pre-image's lists. This is the over-refusal the brief asked about ("a friend redeclared at namespace scope").
- **Cause** (backtrace in `probe-dbg.log`):
  1. `existing_res` → `probe_u` → `compute_key_in(rep, Some(false))`;
  2. → `follow_patterns` → `rule_applies(e, None)` (`keys.rs:628`);
  3. → `entity_view` → `mapped_res` → `existing_res(e)`, which is already in progress, so KEY_CYCLE (`owned.rs:590`).
  - In short, the unmapped probe asks whether `e` is mapped while it is computing the answer.
- **Fix (E1):** pass `view` from `compute_key_by_value` into `follow_patterns` and call `self.rule_applies(e, view)`. It is three lines.
  - With E1 alone, `zz_hf_c` and `zz_hf_d` verify.
  - With E1 and E3, the suites above pass.
  - The same pattern may be worth checking at `keys.rs:320` (`None if self.rule_applies(e, None)`).

## note

- **N1. The criterion is "made by instantiation", not "not a namespace member".**
  - By [namespace.memdef]/3 (C++20), a function first declared as a friend in a non-local class *is* a member of the innermost enclosing namespace; ordinary lookup just does not find it. So keeping a hidden friend of a non-template class is right (`a_hf`, `d_hf`, `h_inl`, `i_unn` are kept), and the real reason for the exclusion is that instantiation made the declaration.
  - The exclusion also drops non-dependent friend *declarations* in a class template (`friend void g_decl(int);`, and `pf1(int)` in `zz_p10`). That is a single real namespace function.
  - This is harmless for the lists: it is listed wherever a namespace-scope declaration is written. Under `existing` it falls under S1.
  - The spec and the landing record should state the made-by-instantiation criterion.
- **N2. `owned_unkeyed == 1` is reached only by a synthetic unit test.** `owned_lists.rs:457` inserts `KeyRes::None` by hand. No real fixture reaches it; the corpus run and my all-roots run both have 0. Mutant Q4 (the unkeyed branch uses `key_namespace`) survives.
- **N3. Placement mutants remain equivalent.** S5 is structural, but placing the list forming anywhere after the unit loop still survives: Q6 (before `own_lists::lists`) and H7 (before `names`). Nothing read after those points is written by list forming under the empty table, so both are equivalent. Only R2/M12 placement (before the unit loop) is detectable, and it is killed.
- **N4. Two more equivalent mutants.** Q5 (`made_by_instantiation(representative(e))` instead of the whole chain) and Q7 (dropping the `!chain.is_empty()` guard) are equivalent on every fixture.
- **N5. The first review's N3 is still open (display only).** Block-scope extern and friend-in-local-class names still lack the qualifier, e.g. `wide e_blk(int)` under `space ns`.
- **N6. Space names are checked by variant only.** An `Identifier` space name is not checked further (an empty identifier is accepted). This is consistent with `Name::validate`. No action.

## Results by question

1. **Inertness holds.**
   - The all-roots probe (`zz_all_lists.rs`) ran over 4,250 dirs and 9 roots, lists on and off: `bad=0`, `unkeyed_dirs=0`. The whole `Output` is equal with the lists on and off, and the lists are valid, round-trip and deterministic.
   - `candidate_namespace` and `all_instantiated` are `&self` and pure. Their callers are `owned_lists.rs:144,150` and `owned.rs:595`, and `existing_res` returns at `owned.rs:563` when there is no existing list or the table is empty.
   - The S5 block (`walk.rs:991-1015`) runs after every `Output` field has been computed. Only `map_unit_owned` sets `owned_lists: true`, and it uses `digest`'s identity closure.
   - **Digest bytes, main against head** (`zz_bytes.rs`, private `SLIP_TEST_ROOT`): 270 sides of 136 dirs (`rules/{existing,instantiated,*friend*}`, the owned_lists fixtures), each under the empty table and under `acme => legacy` with no existing list, with `rule_use` on. All 270 dumps are byte-identical.
2. **The hidden-friend class** (`zz_q2_shapes`, expected output saved; every shape passes `clang++-19 -fsyntax-only`).
   - **Kept:**
     - a hidden friend of a non-template class (`a_hf`);
     - a friend also declared at namespace scope, before (`b_before`, at 3:6) or after (`b_after`, at the friend, 4:51);
     - a friend function template of a non-template class (`c2_tf`);
     - a friend of a nested non-template class (`d_hf`);
     - a local-class friend naming a block extern (`e_blk`);
     - `friend class FX`, and `friend class GX` / `friend struct GY` in a class template, which are written in the pattern;
     - a friend naming an existing namespace function (`f_exist`, at 11:6);
     - hidden friends of non-template classes in an inline namespace (`h_inl`) and an unnamed namespace (`i_unn`, local).
   - **Excluded:**
     - a friend function template of a class template (`c_tf`);
     - a non-dependent friend declaration in a class template (`g_decl`, see N1);
     - the LLVM shapes: `iterator_facade_base`'s `operator+(int, const Derived &)` and `DenseMapIterator`'s `operator==` / `operator!=`;
     - friends of an explicit instantiation definition or declaration (`template struct J<long>`, `extern template struct J<short>`).
   - Nothing listed is anything other than a namespace member declared in source.
3. **`existing_res`.**
   - There was no acceptance on main (M1). The over-refusals S1 (not new) and S2 (predates the round) remain. The non-template hidden friend `zz_hf_e` verifies on both trees.
   - With no existing list, no digest byte changes (Q1).
   - `slip_cli --test declare` passes 45/45 (all expectations pinned).
4. **M1, S1, S2 of the first review.**
   - **Reader probe** (`zz_probe_172_fr1.rs`, raw wire bytes):
     - `disc` gives `Malformed@14 "space key has a discriminator"`;
     - `Constructor` and `UnnamedBy` give `Malformed@14 "space name is neither an identifier nor anonymous"`;
     - a `Class` kind gives `"space kind is not namespace"`;
     - `Anonymous` and `Identifier` are accepted.
   - `validate()` gives the same messages, at paths `spaces[0].space.{disc,name,kind}`.
   - **§8.12 against the code** (`formats/owned_lists.rs:211-286`; the section rows at :63-80):
     - row 1, "an owned list with an empty file", matches;
     - row 2, "owned list file is not a canonical absolute path", matches;
     - row 3, "an owned list with no spaces", matches;
     - row 4: "space kind is not namespace", "space key has a discriminator", "space name is neither an identifier nor anonymous" and "spaces are not strictly ascending by key id" all match;
     - row 5, "space parent is neither root nor a space of this list", matches;
     - rows 6 and 7: "wide/local entries are not strictly ascending by key", "line is 0 and column is not, or column is 0 and line is not" and "longer than 4096 bytes" all match, with wide checked before local as the spec now orders it;
     - section rows 1-3: "an owned_lists section in a shard whose phase is not map", "... status is not ok" and "owned_lists blob ids are not strictly ascending" all match.
   - Row numbers in the code comments are 1-7, as in the spec.
5. **S3, S4, S5.**
   - **S3:** `zz_p08` and `zz_p10` are shipped, and R5, R6 and R7 are killed. `owned_unkeyed` is reached only synthetically (N2).
   - **S4:** the test now compares every section other than 43 and 4 byte for byte, checks that `--owned` adds or drops no section other than 43, and compares the outcome (`slip_cli/tests/owned_lists.rs:268-299`).
   - **S5:** structural. Moving the call before the unit loop is killed (FR1-M12, by `inert` and the fixtures). Moving it only to just before the last derivations survives as an equivalent mutant (N3).
6. **Mutants:** see the table.
7. **Regressions, all green:**
   - `slip_digest`: `owned_lists` 10/10, `records` 14/14, `rules` 21/21, `inert` 8/8;
   - `slip_cli`: `declare` 45/45, `ownership_fold` 9/9, `pitfalls` 21/21.
   - No run exited with status 137 or was killed by `capped-run`.

## Status of the first review's items

| Item | Status |
|---|---|
| M1 (space with a discriminator) | closed |
| S1 (namespace names only) | closed |
| S2 (verbatim messages, row numbers) | closed |
| S3 (R5, R6, R7 test gaps) | closed (`owned_unkeyed` only synthetic, N2) |
| S4 (whole-shard comparison) | closed |
| S5 (structural placement) | closed (N3) |
| N1 (M12 placement in the record) | closed |
| N2 (R4) | equivalent, still survives |
| N3 (display names) | open (display only) |
| N4 (buffer classification) | closed (`classify_path`, FR1-N4 killed) |
| N5 (lax P3 probe) | n/a |
| N6 (blob cache trusts ids) | open, by design |
| N7 (`to_bytes` debug assert) | unchanged |
| Corpus finding (hidden friends listed) | closed for the lists; `existing` follow-ups in M1, S1 and S2 |

## Mutations

Each mutation was applied alone by `mut/apply.py` and reverted with `git checkout -- <file>`.
- `D` mutants ran `slip_digest --lib owned_lists` and `--test owned_lists --test inert --test rules --test map`.
- `M` mutants ran `slip_model --test owned_lists`.

| # | Mutation | File | Result |
|---|---|---|---|
| R5 | drop `chain.reverse()` | owned_lists.rs | killed: wp172_owned_lists_fixtures |
| R6 | `located(e)` | owned_lists.rs | killed: wp172_owned_lists_fixtures |
| R7 | drop `unkeyed += 1` (the `KeyRes::None` branch) | owned_lists.rs | killed: tests::counts_unkeyed_owned_member |
| R4 | drop the `KeyKind::Namespace` skip | owned_lists.rs | survived, equivalent |
| H7 | lists formed before `names` | walk.rs | survived, equivalent (N3) |
| FR1-M1 | drop the disc check | formats/owned_lists.rs | killed: owned_list_reader_rows |
| FR1-S1 | name check back to `validate()` | formats/owned_lists.rs | killed: owned_list_reader_rows |
| FR1-Add | `candidate_namespace` without `all_instantiated` | keys.rs | killed: wp172_instantiated_hidden_friend_excluded_..., _variants, fixtures |
| FR1-N4 | `input.subject_path` for classification | map.rs | killed: wp172_map_unit_owned_non_input_buffer_without_decl_succeeds |
| FR1-M12 | lists formed after `units::collect` | walk.rs | killed: inert::a_rule_that_matches_nothing_changes_nothing, fixtures |
| Q1 | `all_instantiated` uses `any` | keys.rs | killed: _variants, fixtures |
| Q2 | drop the `existing_res` candidate branch (main's behaviour) | owned.rs | **survived**; killed by my `zz_hf_g` (M1) |
| Q3 | candidate check before `listed_res` (whole-namespace coverage lost) | owned.rs | killed: wp172_instantiated_hidden_friend_excluded_... |
| Q8 | candidate branch returns `(true, None)` | owned.rs | **survived**; killed by my `zz_hf_g` (M1) |
| Q4 | unkeyed branch uses `key_namespace` | owned_lists.rs | survived (N2) |
| Q5 | `made_by_instantiation(representative(e))` only | keys.rs | survived, equivalent (N4) |
| Q6 | lists formed before `own_lists::lists` | walk.rs | survived, equivalent (N3) |
| Q7 | drop the `!chain.is_empty()` guard | keys.rs | survived, equivalent (N4) |

## Kiln findings

None.

## Files

Everything is under `/Volumes/AgentWork/slip-helper/.build/review-172/b/`.
- **Probes** (`probes/`):
  - `rules_existing/zz_hf_{a..i}/`: the `existing` fixtures. `e`, `g`, `h` and `i` pass at the head; `a`, `b`, `c`, `d` and `f` are S1 and S2.
  - `owned_lists/zz_q2_shapes/`: the shapes of question 2, with `expect.txt`.
  - `zz_neon.rs`, `zz_bytes.rs`, `zz_all_lists.rs`, `zz_probe_172_fr1.rs`.
- **Logs:**
  - `hf-head.log`, `head-2.log`, `main-build.log`, `main-2.log`: the `existing` fixtures at the head and on main;
  - `e1.log`, `e2.log`, `e3.log`, `e3-suite.log`: the prototypes;
  - `probe-dbg.log`: the cycle backtrace;
  - `q1.log`, `q4.log`, `q7-digest.log`, `q7-cli.log`;
  - `mut/`: `summary.txt`, the `mut-*.log` files, and `zz-Q2-*.log` / `zz-Q8-*.log`.
- **The prototype diff:** `e1-e3-prototype.diff` (E1 and E3 together, not applied).

## Cleanup

- The worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c` has an empty `git status --short`. Its `kiln` submodule was initialised at `040bc36bf`.
- The main worktree `rev-172c-main` was removed with `git worktree remove --force`.
- Its target dir and the private `SLIP_TEST_ROOT` were deleted.