# Review of WP-193 (M4-M1a: block dispositions and renames, pin sets, the case driver; TRUSTED BASE), a neon PR

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-193 is the first plan-side package of the namespace migration (`docs/design/09-namespace-migration.md`). It is the operator's first real use case and on the critical path:
- Under a basis folded by WP-175, each observer writes, for each owned opening under the rule root, the claim its block disposition gives: a rename of `namespace legacy {` to `namespace acme {`, a `keep`, or a `refuse` of a block name that cannot be edited.
- Each `refuse` carries a **pin set**, the units whose staying would cure it. This is a new shard section, `SHRD` 44, and a new edit-set section, `EDTS` 3.
- It adds an in-process **case driver** that later plan packages reuse.

**A wrong answer** is any of these:
- a renamed block that holds a stayer in any configuration or observer;
- a block left unrenamed that must move, with no refusal;
- a nested opening renamed when it must not be;
- a pin set that names a stayer, misses a unit whose staying would cure the refusal, or names a unit that would not cure it;
- a post-image that no longer compiles, or that changes the meaning of a stayer;
- a reader that accepts a malformed section 44 or `EDTS` 3;
- a `pin none` read as absent, or the reverse.

An over-refusal of a common LLVM or libc++ shape is a should-fix; say how common it is.

## Read
- `docs/wp/WP-193.md` on the branch: the scope, the reading list and neon's handback.
- 09 §2, §3.2–§3.5, §5.1, §5.2, §5.5, §8, §9.1–§9.3, §11.2, §11.3 and §17.4 "M4-M1a".
- `spec/edits.md` §2, §4, §5, §6 and §8; `spec/model.md` §2 and §8; `spec/migrate.md`; and any new spec text the PR adds.
- `tests/transform/migrate/INDEX.md` and the cases.

## Neon's claims
- **Formats.**
  - `SHRD` 44: `Pins := list<PinEntry>`, non-empty and strictly ascending by site. `PinEntry := (site: Place | InsertSite, pins: list<KeyId>)`, strictly ascending; an empty list means `pin none`. It is only written with `edits` 32 and no failure, and is in bijection with the `Refuse` claims.
  - `EDTS` 3: a union per site across the refusing observers, in `slip_reduce`. It keeps `pin none` distinct from absent, and drops the refusals of subjects that were not selected.
  - Both are omitted when empty. No existing payload changed.
  - Reader guards are in `crates/slip_model/tests/pins.rs`.
- **The driver** (`crates/slip_refactor/tests/common/migrate_driver.rs`) runs round-0 facts → fold → round-1 claims → `verify_basis` → reduce → apply, then compares the post-image byte for byte and the rendered `refuse(...) … pin …` lines (§11.2). It uses `MigrateClaimBuilder` and `plan_unit` in `relocate/blocks.rs`.
- **Cases:**
  - `move-braces-from-macro-refused` passes.
  - Six cases wait on WP-195's R3; neon says the only remaining diff is the external qualifiers:
    - `move-block-renamed`;
    - `move-nested-form`;
    - `move-all-stayers-untouched`;
    - `move-out-of-line-qualifier`;
    - `move-unnamed-inside`;
    - `move-extern-c-inside`.
  - Six unassigned passing cases are reported.
- **Mutants:** 6 of 6 killed.
- **Gate:** full `cargo xtask ci` is green on `5ac3434ea`.

## The unit
- PR #54, branch `wp/193-m4-m1a-block-renames`, head `5ac3434ea`. Its base is `wp/175-facts-fold-basis` at `5ffffd25d` (WP-175 FR6).
- Neon has been asked to merge 175's current head `bb5542b31` (FR7 + FR8). If a newer head of the branch exists when you start, review that one and say which.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-193`. Create it with `git -C /Volumes/AgentWork/slip-helper/slip worktree add --detach .worktrees/rev-193 <head>`, then run `git submodule update --init kiln` inside it. It is yours alone. Remove it at the end with `git worktree remove`.
- The unit's own diff: `git diff 5ffffd25d <head> -- crates spec docs tests`, minus any merge of 175 or main.

## The questions
1. **Block dispositions and renames.** For each disposition M1, M2, M5 and M6, does the claim written match 09 §5.1 in every observer? Build trees of 2 or 3 TUs and drive them with the in-process driver:
   - a block mixed only in one configuration;
   - a reopened namespace in two headers;
   - the nested form `namespace legacy::detail {`;
   - an inline namespace;
   - an unnamed namespace or `extern "C"` inside;
   - a block opened by a macro (owned macro, read-only macro);
   - a block whose name comes through `#define`;
   - a block in a header that one observer owns and another reads only;
   - a block whose opening and closing brace are in different files.

   Compile every post-image with `clang++-19 -std=c++20` and link where possible.
2. **Pin sets.** Is each pin set exactly the units whose staying cures the refusal (09 §11.3)? Build refusals where:
   - two units both need to stay;
   - the cure is in another TU;
   - a stayer already sits in the block;
   - observers disagree.

   Check the `EDTS` 3 union across observers, `pin none` against absent, and the drop of unselected subjects. Can a union across observers produce a set that cures nothing?
3. **Format readers.** Fuzz `SHRD` 44 and `EDTS` 3:
   - unsorted and duplicate sites;
   - an empty list where the format says it must be non-empty;
   - an unknown tag;
   - a key that is not a mover;
   - a section 44 without `edits` 32, or with a failure;
   - a refusal with no pin entry, and a pin entry with no refusal.

   Each must be refused by the reader. Is the format registered as `spec/model.md` §8 requires, with counters registered?
4. **The driver and the waiting cases.** Is the driver faithful to what `slip migrate` (M4-C1) will do, or does it skip a step: the round-0 facts, `verify_basis`, or the consulted list? For the six waiting cases, check neon's claim yourself: is the diff only R3's external qualifiers? Show each diff. Is any `xfail` hiding a different failure?
5. **The basis lookups.** Is every lookup the package makes recorded as consulted, negative ones included? Find a lookup that is not.
6. **Mutants.** Re-run neon's 6. Add up to 8 of your own aimed at Q1 and Q2, for example:
   - the rename keyed on one observer only;
   - the pin set taking the first observer's set;
   - the union dropping `pin none`;
   - the reader accepting unsorted sites;
   - a nested opening renamed with its parent;
   - a read-only macro block name renamed.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
7. **Run unfiltered:**
   - `slip_refactor`: `--test relocate_blocks`, `relocate_fold`, `relocate_render`, `--test fold`;
   - `slip_model`: `--test pins`, `--test migrate`;
   - `slip_reduce --lib`;
   - `slip_cli --test pitfalls`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-193 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_refactor --test relocate_blocks`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-193`, and remove it at the end by its full path.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` may fail once. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-193/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.

## Final message
Your final message is your findings document, as text. It is extracted verbatim, and you cannot write report files. It holds:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal tree, the observers and the images;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- answers to Q1–Q7;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
