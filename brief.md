# Re-check of the WP-172 stage 1 follow-ups (`existing` and instantiated hidden friends; TRUSTED BASE)

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. In the namespace migration (`docs/design/09-namespace-migration.md`), `existing` names owned entities that are already in the target namespace. `existing_res` (`crates/slip_digest/src/owned.rs`) and the key machinery (`crates/slip_digest/src/keys.rs`) decide whether an entity is existing.

This is trusted base:
- **An entity wrongly counted as existing is a wrong answer**, because moved code is then keyed as if it were already there.
- An entity wrongly counted as not existing fails closed: the observer is indeterminate. That is an over-refusal, which is must-fix when it hits common LLVM shapes such as `iterator_facade_base` and `DenseMapIterator` hidden friends.

## Background
- `docs/wp/WP-172.md`: "Stage 1 merge (coordinator, 2026-11-29)", which lists the items M1, S1, S2, N1 and N2, and "Stage 1 follow-ups".
- `spec/verify.md` §2.1, `spec/digest.md`'s ownership paragraph, and `spec/landed/exec/WP-172.md` §6 and §7.
- The FR1 re-check: `/Volumes/AgentWork/slip-helper/.build/review-172/b/findings.md`, with its probes in `.build/review-172/b/probes/`.
- The implementer's brief: `/Volumes/AgentWork/slip-helper/.build/impl-172-fu/brief.md`. Its logs are in `.build/impl-172-fu/logs/` and `mut/`.
- **The implementer's claims:**
  - **S2:** `follow_patterns` takes the caller's `view`, which ends the KEY_CYCLE.
  - **S1:** a friend made entirely by instantiation is existing only if every class template whose instantiation declared it is existing.
    - `Walk::instantiating_class` climbs from a member class of an instantiation to the namespace-member template; if it finds none, the friend is not existing.
    - `spec_info` is checked on every record kind.
  - **M1:** the `hidden-friend-of-moved-template` fixture ships.
  - **N1** and **N2** are documented.
  - Byte-identical to main without an `existing` list (288 sides).
  - Guards G1a–G5b and 15 variants, all as expected.
  - 13 mutants: all killed except Q4 and one climb mutant, both argued equivalent.
- **Open points the implementer raised:**
  - G2 refuses a correct change: a friend declared by existing `S<int>` and defined by moved `R<int>`. I have ruled this acceptable for now, because it fails closed. Confirm that it is only an over-refusal and never lets a wrong answer through.
  - G4's point-of-instantiation half has no mutant.
  - G1a has no mutant that only it kills.
  - An older bug: a pattern friend in an out-of-line member class definition is keyed as a namespace candidate (`in_templated_class` climbs lexical contexts only). It fails closed.

## The unit
- The commit is `9ccf105f` on `wp/172-existing-friends`, off main `9fc7a123`.
- The worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c`, detached at `9ccf105f`, and is yours alone. The coordinator gates the full ci with current main merged in, separately.

## The questions
1. **Wrong answers in S1's rule.** The bug class is "an entity counted as existing whose declaration is not in existing code".
   - Go past G1–G5. Each probe needs pre and post images compiled with `clang++-19 -std=c++20 -fsyntax-only` and the `rules/existing` harness. Probe at least these shapes:
     - a friend declared by an existing template's instantiation whose arguments are moved types;
     - a friend declared in both an existing and a moved template;
     - a friend of a partial specialisation;
     - a friend of a member template of an existing class;
     - a friend of an existing template's nested class instantiated inside moved code;
     - a friend function template;
     - a friend made by an explicit instantiation in moved code;
     - a friend reached through an alias template;
     - a friend in an inline namespace that one side sees as existing.
   - Can the climb in `instantiating_class` stop at the wrong template, for example through a local class or a lambda's closure inside an instantiation? Can it run without end?
2. **S2.** Is the KEY_CYCLE gone as a class? The other `rule_applies(_, None)` site in `key_in` is argued safe in a comment; check that argument. Try a probe that goes through both sites.
3. **G2 and the older out-of-line bug.** Confirm that both only refuse, and never give a wrong `verified` or a wrong `equal`. Estimate how often each would hit LLVM, using a grep for the shapes in `.corpus/llvm`. Read only; do not run the corpus.
4. **Mutants.** Re-run the implementer's mutants. Add up to 6 of your own aimed at Q1. Revert each with `git checkout -- <file>`.
5. **Regressions.** Run:
   - `cargo test -p slip_digest --lib`, `--test rules`, `--test owned_lists`, `--test differ`, `--test equal`;
   - `-p slip_cli --test owned_lists`;
   - `-p slip_verify`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test rules`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-172c`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running.**
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-172/c/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links.
- Never run a test binary bare.
- A known flaky test, `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208), may fail once in `--lib`. If it does, rerun it alone and say so.
- `git status --short` must be empty at the end.

## Final message
Your findings document, as text:
- the verdict (merge or not);
- wrong answers, each with a minimal reproduction and clang's result;
- must-fix, should-fix and notes;
- answers to Q1–Q5;
- the mutation table;
- Kiln findings, each with a reproduction.
