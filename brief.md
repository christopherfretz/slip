# Independent review of WP-185 (API-D1a: tree digest, authentication tree, holed digest, spine; TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are the independent reviewer of WP-185 for Slip, a semantically aware C++ refactoring and verification tool written in safe Rust on the Kiln front end. You get the spec and the code, not the author's reasoning: form your own view.

WP-185 adds functions to `slip_digest` that verification of structural edits will rest on (08 §9.2). Verification compares each edited entity before and after **with holes at the edit sites**. The pre-image is not parsed at verify time; a **spine** stored by map stands in for it, and the trusted base must not trust the spine. The wrong answers here are:
- a holed digest that is **equal** when something outside the holes changed;
- a spine that is **accepted** when it is not this entity's, or was altered;
- `locate` choosing a hole **larger** than the edit, so that a change outside the edit is hidden inside the hole;
- results that depend on node identity rather than position.

## Read
- `docs/wp/WP-185.md`: Scope, Deliverables 1–7, Tests, "Mutations to kill", and neon's handback at the end.
- `docs/design/08-transform-api-v1.md`: §9.1, **§9.2 in full** (rules 1–5, the two spine checks, the ties, "Sharing and bounds", "Templated entities"), §13 and §16.2 "API-D1a".
- `spec/digest.md`, including the new §15, which is normative, and rule 2 (no locations); `spec/landed/digest/WP-185.md`; `spec/verify.md` §2.2.
- Kiln `kiln/spec/ast.md` §21 (extents; §21.2 wrapper and nothing-written kinds).
- The code: `crates/slip_digest/src/tree/*`, `lib.rs`, `tests/tree_spine.rs`, `tests/map.rs`.

## The unit
- PR #38, head `4291ed2c`. It holds main `43cec8fc`, and its full gate here is green.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185`, detached at `4291ed2c`. It is yours alone.
- Neon's claims:
  - the change is purely additive: about +10k lines, no existing stream touched, and `scheme` stays 3;
  - `t(n)` uses SL_2(F_p) associative list Merkle trees, and local refs are by place;
  - class bodies are delegated to `decl_class::record_data`/`record_definition`;
  - `a(n)` is implemented;
  - the holed digest absorbs one `LValueToRValue` and makes list holes count-invariant;
  - `locate` works on byte ranges;
  - the wire-format `Spine` has a `FullTree` fallback;
  - `check`, `holed_from_spine` and `copy_source_from_spine` are implemented;
  - 10 of 10 mutants are killed.

## The questions
1. **Soundness of the hashing.** Find a pair of entities, or two images of one entity, whose holed digests are equal although a token outside the holes differs in meaning. Check each pair with clang 19. Look at:
   - **The attribution table.** Is every field the entity digest attributes to a node in that node's shallow part? Take a field from `spec/digest-kinds.md` and look for it in `t(n)`: callee, implicit conversions, declaration types, name keys, template arguments, value categories, constants, lambda captures, default arguments, attributes.
   - **The list hash.** SL_2(F_p) products, like any associative hash, ignore bracketing. Can two different child lists, or a list and a nested list, produce the same product? Are the generator matrices and `p` sound, with no known collisions such as Tillich–Zémor's? Does the encoding of each child frame its length and kind, so that `[a, b]` and `[ab]` differ? Cite what the code does.
   - **Hole markers.** Does a hole hash its content's type and value category exactly as rule 5 says, and nothing else? Can a hole in one list and a hole in another list of different length collide when the surrounding structure differs?
   - **Positions vs. identity.** Take an instantiated body in which a shared node stands at several positions: is each position hashed once? Is a template's pattern ever confused with its instantiation?
2. **Locate.** Implement 08 §9.2's tie rules adversarially:
   - an implicit node over a written one;
   - equal extents through a macro, and without one (`Foo(x)`);
   - zero-length ranges at a child's first and last byte;
   - a macro argument expanded twice, which must be `unaligned`;
   - ranges crossing a child boundary;
   - a range inside a comment or whitespace between children;
   - CRLF;
   - `>>` split into two `>`;
   - a range inside a string literal.

   Can `locate` ever return a hole larger than the smallest covering node? Can it return a hole when it should say `unaligned`?
3. **The spine is untrusted.** Construct malicious spines:
   - one taken from another entity;
   - one with a sibling swapped, an extent altered, or a flag flipped;
   - truncated or padded;
   - one that stops above the node `locate` must reach;
   - one whose terminal brackets lie;
   - a `FullTree` substituted for spines, or the reverse;
   - one with serialisation edge cases (lengths and counts at their limits, trailing bytes).

   Each must be rejected. Does `check` recompute both roots from the spine alone? Does `holed_from_spine` equal `holed` on the tree for every subset? Extend the property test with your own random entities.
4. **Bounds.** Measure the spine size and the time on the 10,000-statement block, the 5,000-`+` chain and a deep nesting near `DEPTH_LIMIT`. Is the fallback chosen exactly when spines exceed the tree? Is there any input on which the walk recurses without bound or overflows the stack? Use `crate::STACK_SIZE` threads as the tests do.
5. **Additivity.** Confirm that no existing digest stream changed. Run `slip_digest --test differ`, `--test equal` and `--test determinism` with output compared against main, and grep the diff for edits outside `tree/`.
6. **Mutants.**
   - Re-run the WP's "Mutations to kill" and neon's 10.
   - Add up to 10 of your own, aimed at Q1–Q3. Each must be killed by a non-`zz` test, or it is a finding.
   - Revert each with `git checkout -- <file>`.
7. **Regressions.** Run `slip_digest --lib`, `--test tree_spine` and `--test map`.

## Method and host rules
- Use narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-185 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test tree_spine`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-185`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running.**
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-185/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links.
- Never run a test binary bare.
- Known flaky test: `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- `git status --short` must be empty at the end.

## Final message
Your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal reproduction;
- must-fix, should-fix and notes;
- answers to Q1–Q7;
- the mutation table;
- Kiln findings, each with a reproduction.
