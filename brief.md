# Targeted re-check of WP-172 stage 1 fix round 1 (inert owned lists, blobs, SHRD section 43), plus a change to WP-144's `existing_res`. TRUSTED BASE, a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 1 of WP-172 stage 1 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. Stage 1 forms per-file **owned lists** (the namespace-scope entities owned code declares, per namespace space) after the digest walk, inert: they must not change any byte of the existing `Output`. Stage 2 will carry them. **Any change to a digest when the lists are on, any wrong list that a later stage would trust, or any wrong acceptance in WP-144's `existing` check is a wrong answer.**

## Background
- The first review: `/Volumes/AgentWork/slip-helper/.build/review-172/findings.md` (probes `probes/`, mutants `mut-*.log`, `mut-summary.txt`). No wrong answer; M1 (reader accepts a space key with a discriminator), S1–S5, notes N1–N4.
- The coordinator's corpus run on LLVM (`/Volumes/AgentWork/slip-helper/.build/wp172-corpus/phaseB.log`, `names.py`) found **instantiated hidden friends listed** as namespace-scope owned entities (iterator.h, DenseMap.h, StringMap.h, STLExtras.h). That was added to FR1 as a must-fix: they are not namespace members ([namespace.memdef]/3; found only by ADL), so they must not be listed.
- Neon's FR1 handback (PR #34, head `3a93e548`, main `7bf430e5` merged; see `docs/wp/WP-172.md` and `spec/landed/exec/WP-172.md` §4):
  - M1 refuse non-`None` `Space.disc`; S1 `Space.name` is `Identifier` or `Anonymous`; S2 verbatim §8.12 messages and rows 1–7; S3 adopted `zz_p08_static_same_file`, `zz_p10_friends_externs`, `owned_unkeyed == 1`; S4 full-shard CLI inertness plus `outcome` equality; S5 a structural post-`Output` check in `walk.rs`; N1 M12 placement; N4 error-free buffer classification in `map_unit_owned`.
  - **Hidden friends:** a shared `Walk::candidate_namespace` (`crates/slip_digest/src/keys.rs`) excludes instantiated hidden friends, used by `owned_lists.rs` **and by WP-144's `owned.rs::existing_res`** (checked after `listed_res(n)`). Neon reports that WP-144's `existing_res` had the same hole: an instantiated hidden friend could match a per-entity `existing` / `existing_local`. Pattern hidden friends are keyed under the befriending class template (`friend_class`) and so are never namespace candidates.
  - Variants (`wp172_instantiated_hidden_friend_variants` in `crates/slip_digest/tests/owned_lists.rs`): include, macro, template/instantiation, unnamed/inline, nesting, both orders. 11/11 FR1 mutants killed.

## The unit
- Head `3a93e548` (current main `7bf430e5` merged). The coordinator's full gate runs separately; do not run one.
- Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c`, detached at `3a93e548`. Yours alone.
- The round: `git log --oneline origin/main..3a93e548` and the diff of its non-merge commits; ignore main's changes.

## The questions
1. **Inertness still holds.** Re-run the first review's all-roots probe (4,093 dirs over 9 roots, lists on vs off, whole `Output` equal). The new `candidate_namespace` and the S5 structural check: does either run before `Output` is complete, or write state the walk later reads?
2. **The hidden-friend exclusion, as a class.** Is every entity that is not a namespace member excluded, and every one that is kept? Try:
   - a hidden friend of a non-template class (never instantiated: is it excluded? it is not a namespace member either until redeclared);
   - a friend that **is** also declared at namespace scope (before or after the class): it must be listed;
   - a friend function template of a class template; a friend of a nested class; a friend declared in a local class;
   - a friend class (`friend class X;` introducing `X`) and a friend that names an existing namespace function;
   - a hidden friend in an inline namespace and in an unnamed namespace;
   - the LLVM shapes: re-run `/Volumes/AgentWork/slip-helper/.build/wp172-corpus/` tooling only if it runs without a corpus build (no corpus runs); otherwise write the shapes from `names.py`'s output by hand (DenseMap iterator `operator==`, `iterator_facade_base` friends).
3. **WP-144's `existing_res` change (trusted base).** Reproduce the hole on main `7bf430e5`: a per-entity `existing` naming an instantiated hidden friend that is accepted there and refused (or unused and indeterminate) here. Then: is any entity that **should** match `existing` now refused (over-refusal), e.g. a friend redeclared at namespace scope? Does the change alter any digest byte with no `existing` list (compare whole-`Output` digests on a few files at main and at the head, private `SLIP_TEST_ROOT`)? Does `cargo test -p slip_cli --test declare` still give 45/45 with the same verdicts?
4. **M1, S1, S2.** Re-run the first review's reader probes. Quote §8.12's table and compare each message and row number with the code.
5. **S3, S4, S5.** Is `owned_unkeyed == 1` now reached by a real fixture? Does the CLI inertness test compare the whole shard? Does the S5 check fail if the call is moved before `Output` is complete (mutate it)?
6. **Mutants.** Re-run the first review's survivors (`mut-summary.txt`), at least 4 of FR1's 11, and up to 8 of your own aimed at questions 2 and 3.
7. **Regressions.** `cargo test -p slip_digest --test owned_lists --test records --test rules --test inert`, `-p slip_cli --test declare --test ownership_fold --test pitfalls`.

## Method
- Narrow tests only, e.g. `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test owned_lists`.
- Check C++ shapes with `clang++-19 -std=c++20 -fsyntax-only`.
- One cargo command at a time. Long commands run in the background; wait with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Probes are untracked and prefixed `zz_`. Copy them under `/Volumes/AgentWork/slip-helper/.build/review-172/b/`, then delete the originals by explicit path.
- Apply mutants one at a time; revert each with `git checkout -- <file>`.
- For a digest-byte comparison, use a private `SLIP_TEST_ROOT` under `/build/slip-helper/` and remove it after. To build main for comparison, use a second private worktree only if needed, created with `git worktree add --detach` under `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172c-main`, and remove it with `git worktree remove --force` at the end.
- `git status --short` must be empty at the end, apart from `kiln`.

## Host rules
- Source env.sh in the same command as cargo.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern.
- No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links.
- Never run a test binary bare.
- Status 137 or `capped-run … killed` is a finding.

## Final message
Findings ranked: wrong-answer; must-fix; should-fix; note. Each with file:line, a probe and a fix. Include the status of each first-review item (closed/open), the mutation table, and any Kiln findings with self-contained reproductions. Write the same text to `/Volumes/AgentWork/slip-helper/.build/review-172/b/findings.md`; if writing it is refused, put the whole text in your final message.
