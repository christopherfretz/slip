# Re-check of WP-185 fix round 1 (tree digest, authentication tree, holed digest, spine and locate; TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 1 of WP-185 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-185 adds the functions in `slip_digest` that verification of structural edits rests on (08 §9.2). Verification compares each edited entity before and after **with holes at the edit sites**. A **spine** that map stores stands in for the pre-image, and the trusted base must not trust it.

**A wrong answer** is any of these:
- a holed digest that is equal when something outside the holes changed;
- a spine accepted when it is not this entity's, or was altered;
- `locate` choosing a hole larger than the edit;
- a result that depends on node identity rather than position;
- a crash or stack overflow on untrusted bytes.

## Read
1. The first review, which this round answers: `/Volumes/AgentWork/slip-helper/.build/review-185/findings.md`. It lists wrong answers 1–7 (WA1–WA7), seven should-fixes and notes. Its probe is `.build/review-185/zz_review185.rs`, its mutants are in `mut/`, and its logs are `run-*.log`.
2. `docs/wp/WP-185.md` on the branch: neon's FR1 handback.
3. `spec/digest.md` §15 (normative; amended: §15.2's list of context facts, §15.3, §15.5 and §15.6), `docs/design/08-transform-api-v1.md` §9.2 as amended, and `spec/landed/digest/WP-185.md`.

## Neon's claims (FR1)
- **WA1:** `encode_merkle_t` commits each child's and subtree's `MerkleT` in `auth_leaf_hash` and `auth_merkle_hash`. Both forgeries ship as tests, with 6 variants.
- **WA2–WA5:** attribution is fixed for:
  - lambda call-operator bodies and captures;
  - concept constraints;
  - local class names in `__func__`, `__PRETTY_FUNCTION__` and `__builtin_FUNCTION()`;
  - block-scope parameter attributes and defaults.

  Indeterminate trees set `NodeFlags::INDETERMINATE`, and every consumer refuses them. An audit over the `differ` corpus finds 0 misses (was 59).
- **WA6:** `node_covers` and `spine_node_covers` descend whenever the extent or bounds cover the range, and otherwise refuse with `Unaligned`. K10 is used through `Ast::decl_extent(d).full` under `FrontEndOptions::decl_extents`. The corpus `locate` probe finds 0 holes larger than the smallest written node (was 172).
- **WA7:** `MAX_DECODE_DEPTH = 65_536`, with iterative `Drop` and iterative walks. A 400k-level chain runs on a normal thread. It audited 105 functions in `tree/`.
- **SF1–SF7:**
  - `FullTree` caches are validated;
  - `any_unknown` is honoured;
  - places are documented as bound by the key and ignored by verify;
  - L2R absorption through paren chains is done;
  - `stop_places` takes the zero-length disagreements from 3,029 to 0;
  - an exact fallback rule, `full_len <= pruned_len`;
  - Slip's redundant `written_range` call is gone. The rest of the O(N²) cost is Kiln K2 (`expr_extent.rs:217,326`).
- 13 of 13 mutants are killed: R1–R4, R9 and R10, plus one per ruling.

## The unit
- PR #38, branch `wp/185-tree-digest-spine`, head `9c7f9fb8`. It holds main `fa4befd3`, and neon's full ci on that head is green. Main has since gained WP-126 and WP-209; the coordinator merges main and gates.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185`. Move it first: `git checkout -q --detach 9c7f9fb8 && git submodule update -q kiln`. It is yours alone.
- The round: `git diff 4291ed2c 9c7f9fb8 -- crates spec docs`, minus main's merges. Use `git log --first-parent 4291ed2c..9c7f9fb8` to find them.

## The questions
1. **WA1–WA7 closed as classes?** Re-run every probe of the first review (`zz_review185.rs`, the forgeries, the property test, the corpus probes, deep-drop and chain-split). Then go past them:
   - **WA1:** forge each authenticated field in turn:
     - `t`, `a`, bounds, `any_unknown` and `count`;
     - the kind and flags of a pruned node, including `INDETERMINATE`;
     - the order of siblings;
     - a subtree moved to another parent at the same depth.

     Is every field `check` reads now committed? Is anything that `holed` or `locate` reads not committed?
   - **WA2–WA5, the class "a field the old digest reads that `t` misses":** neon's audit runs over the `differ` corpus. Build pairs outside it, each with a change outside the hole:
     - a `noexcept(expr)`;
     - an explicit-specifier `explicit(expr)`;
     - a default member initialiser in a local class;
     - a structured binding;
     - a `static_assert` message;
     - `asm` labels;
     - `[[assume]]`;
     - a coroutine's promise type;
     - a nested lambda in a default argument;
     - a requires-expression's nested requirement;
     - `decltype(auto)`;
     - a lambda's template parameter list;
     - a capture's init.

     Is the holed digest equal while the old digest differs? Are indeterminate trees refused on every path?
   - **WA6:** zero-length and one-character ranges at every child boundary, and ranges in macro expansions and in `#include`d text. Does `decl_extents` off give `Unaligned` everywhere `locate` needs an extent? Is it ever off in a production path that reaches `locate`?
   - **WA7:** a 10M-level spine (does `MAX_DECODE_DEPTH` refuse it, without overflow?). Long sibling lists, a wide and deep trie, and `normalize` on adversarial tries. Time and memory of each.
2. **The should-fixes.**
   - **SF1:** forge each `FullTree` cache field.
   - **SF2:** a pruned subtree with `any_unknown` inside a range.
   - **SF3:** is "places bound by the key, ignored by verify" true? Find a place flip that changes a holed digest or a `locate` result.
   - **SF4:** paren chains with casts between them.
   - **SF5:** re-run the property test; it must have 0 disagreements and 0 cases where both answers are Ok and different.
   - **SF6:** the exact fallback rule at 5k, 20k and 50k terms, with sizes.
   - **SF7:** the times of `entity_tree` at 5k, 10k and 20k in a debug build. Is the remaining cost really all in Kiln K2? Profile to show it.
3. **No existing stream changed.** Is the digest of every existing fixture byte-identical to main, with `scheme` still 3? Is the tree code reached from any production digest path today?
4. **Mutants.** Re-run R1–R10, the first review's survivors, and neon's M-WA1 to M-WA7. Add up to 8 of your own aimed at Q1 and Q2, for example:
   - one authenticated field left out of `auth_leaf_hash`;
   - `INDETERMINATE` not checked in `holed_at_places`;
   - `MAX_DECODE_DEPTH` off by one;
   - `node_covers` using the extent when bounds are wider;
   - `stop_places` not tracked.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
5. **Regressions:** `slip_digest --lib`, `--test tree_spine`, `--test tree_spine_corpus`, `--test map`, `--test differ`, `--test equal`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test tree_spine`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-185b`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Check every C++ pair with `clang++-19 -std=c++20 -fsyntax-only` on both sides.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-185/b/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs (the `tree_spine_corpus` test is fine).
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- Status 137 or `capped-run … killed` is a finding.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each of the first review's items;
- answers to Q1–Q5;
- the mutation table;
- Kiln findings, each with a standalone reproduction.

Also write it to `/Volumes/AgentWork/slip-helper/.build/review-185/b/findings.md`.
