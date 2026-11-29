# Re-check of WP-185 fix round 2 (tree digest, authentication tree, holed digest, spine and locate; TRUSTED BASE)

(model: opus; 2026-11-29)

You are re-checking fix round 2 of WP-185 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-185 adds the functions in `slip_digest` that verification of structural edits rests on (08 §9.2). Each edited entity is compared before and after **with holes at the edit sites**. A **spine** that map stores stands in for the pre-image, and the trusted base must not trust it.

**A wrong answer** is any of these:
- a holed digest that is equal when something outside the holes changed;
- a spine accepted when it is not this entity's, or was altered;
- `locate` choosing a hole larger than the edit;
- a result that depends on node identity rather than position;
- a crash, a stack overflow or unbounded memory on untrusted bytes.

Round 2 was done by an Opus implementer here (policy b). Treat its claims as claims.

## Read
1. **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-185/b/findings.md` (MF1–MF3, SF-A to SF-E, notes, mutation table). Its probes are in `.build/review-185/b/` (`merkle_head.rs`, `pairs/`, `mut/`, `*_steps.sh`, logs). The first review is `.build/review-185/findings.md`.
2. The rulings: `/Volumes/AgentWork/slip-helper/.build/impl-185-fr2/brief.md`. The implementer's scratch, probes and `mutation_table.md` are in `.build/impl-185-fr2/`.
3. `docs/wp/WP-185.md`, "### Fix round 2 (Opus implementer, 2026-11-29)", with the field table. `spec/digest.md` §15, amended in §15.2–§15.6. `spec/landed/digest/WP-185.md`.

## The implementer's claims (FR2)
- **MF1:** `a(n)` now commits `children_bounds` and `children_any_unknown`. The root's bounds and `any_unknown` are derived from committed fields. Both repros give `AuthRootMismatch`. A sweep over the field table: 1,162 forgeries, 0 accepted.
- **MF2:** each FullTree head refuses `pending + k > remaining/35` and `read + pending + k > MAX_DECODE_ITEMS`. The places count (2 B) and the types count (32 B) are bounded the same way. Bombs of 41, 78 and 152 B are refused in under 12 µs.
- **MF3:**
  - iterative Drop, Clone, PartialEq and Debug on `HoleTrie`, `TreeNode`, `SpineNode` and `SpineMerkle`;
  - `spine()` no longer clones per level;
  - **new:** the builder's `run_tasks` re-entry (`try` handlers, condition variables, init-list fillers, block-scope parameters) is bounded at `MAX_TREE_NESTING = 512`, with cause `tree/nesting-limit`.
- **SF-A:** `spine()` computes decode cost the way decode does. It falls back to FullTree, or returns `TreeError::SpineLimit`.
- **SF-B:** `locate_in_spine` and `spine()` are linear, and unit tests count the work.
- **SF-C, by refusal:** without the `decl_extents` table every tree is `Unaccounted("tree/no-decl-extents")`.
- **SF-D:** `locate_in_spine` refuses an indeterminate spine.
- **SF-E:** O3 and O4 are killed.
- **Two more fixes:**
  - `lexical_ctx` is written on every declaration node, which fixes 6 corpus friend-function-template misses;
  - a list run end or insertion index must come from a `Leaf` or a count-1 block, else `SpineTooShallow` (§15.5).
- **Mutants:** 60, of which 57 killed and 3 equivalent (M-WA2, M-WA2b, MF3c). Three small edits for clippy came after the mutant run.
- **Not done or new, stated by the implementer:**
  - O1 and O2 are unreachable by forgery;
  - pruned items are refused only after reading, up to about 387 MB;
  - the public `holed` ignores hole paths that leave the tree;
  - an `#include` in a body over-refuses.

## The unit
- Neon's branch `wp/185-tree-digest-spine`, head `65e88bb52`. That is round 2 (`eca3aeff9`) plus a clean merge of main `a3599faf9`. The coordinator gates it (`wp185fr2`); do not run ci.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185`. It is the implementer's former worktree, now at `65e88bb52`. Do not commit; it is yours alone.
- The round: `git log --first-parent 9c7f9fb8..eca3aeff9`, and the diff from `a0ff6a114` (FR2's main merge) to `eca3aeff9`.

## The questions
1. **MF1–MF3 closed as classes?** Re-run every probe of re-check b. Then go past them.
   - **MF1, the class "a field `check`, `holed` or `locate` reads that no root commits":**
     - Walk the field table against the code yourself.
     - Forge each field the table lists as derived or uncommitted, for example `places`, the types table, a `Pruned` under a `Branch` next to a `Leaf`, and a `Branch` split.
     - Then check that a forged `places` cannot change any result of `holed`, `locate` or copy-source, and that `spine_key` really binds it.
   - **MF2, the class "a count in the bytes that sizes an allocation or a loop before the bytes back it":**
     - List every count the decoder reads (FullTree, Pruned, places, types, any length prefix, any `Vec::with_capacity`, `reserve` or `repeat`) and bomb each one.
     - Measure peak RSS of a decode thread with VmHWM, as the implementer did.
     - Is the 387 MB pruned read acceptable? Find the worst memory-per-input-byte ratio you can for any input under 1 MB.
   - **MF3, the class "recursion depth chosen by untrusted bytes or by source nesting":**
     - Search the call graph of `tree/` for every recursive function, including trait impls (`Hash`, `Ord`, `serde`-like, `fmt`) and closures.
     - For each, drive it past its bound on a 2 MiB thread.
     - The builder bound of 512: does it fire before any overflow for every re-entrant construct? Try nested lambdas, statement expressions, nested `requires`, nested class definitions in functions and deep `if`/`else if` chains.
     - What do real LLVM and libc++ functions reach? Grep or reason from the corpus; no corpus run.
2. **The two new fixes.**
   - **`lexical_ctx` on every declaration node:** does it change any digest of an existing fixture? Is `scheme` still 3? Is any old digest byte-changed?
   - **The leaf rule for run ends:** build a spine where a run end sits in a pruned block at every depth. Does `spine()` always expand enough for its own `locate`? Can a valid edit be refused as `SpineTooShallow` on a spine that `spine()` itself built? If it can, how often in the corpus probe?
3. **SF-A–SF-E and the notes.**
   - SF-A: both bodies at the limit, and one past.
   - SF-B: confirm linearity with your own timings at 10k, 20k and 40k.
   - SF-C: is every production caller of the tree code run with `decl_extents` on? Name the call sites.
   - SF-D: done?
   - The implementer's "not done" list: is each acceptable for trusted base?
4. **No existing stream changed.** Is the digest of every existing fixture byte-identical to main? Is tree code reached from any production digest path today?
5. **Mutants.**
   - Re-run the implementer's 60. Because three edits came after their run, re-run at least the ones in `locate.rs` and the unit-test helpers.
   - Add up to 8 of your own aimed at Q1 and Q2, for example:
     - `children_bounds` committed but not checked;
     - the FullTree head bound using `remaining/34`;
     - the places count bound dropped;
     - `MAX_TREE_NESTING` checked after the re-entry;
     - the leaf rule accepting a count-2 block;
     - `lexical_ctx` written only on the root again.
   - Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
6. **Run unfiltered:** `slip_digest`: `--lib`, `--test tree_spine`, `--test tree_spine_corpus`, `--test map`, `--test differ`, `--test equal`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test tree_spine`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-185c`, and remove it at the end by its full path.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` may fail once in `--lib`. Rerun it alone and say so.
- Check every C++ pair with `clang++-19 -std=c++20 -fsyntax-only` on both sides.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-185/c/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs (the `tree_spine_corpus` test is fine).
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- Status 137 or `capped-run … killed` is a finding.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text. It is extracted verbatim, and you cannot write report files. It holds:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each of re-check b's items;
- answers to Q1–Q6;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
