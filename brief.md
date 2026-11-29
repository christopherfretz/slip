# Review of WP-172 Stage 2 follow-ups (reason codes, produced spaces, silent amendments; TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are the independent reviewer of the WP-172 Stage 2 follow-ups for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

In the namespace migration (`docs/design/09-namespace-migration.md`), the `existing` entries of a `DECL` name owned entities that are already in the target namespace. Stage 2 (merged `05e5322a`) generates them from per-TU owned lists, through `slip declare`'s `enumerate`, `members` and `unlisted`. Its review found no wrong answer, but five follow-ups. **The centre of this review is any path on which `slip verify` says `Verified` for a pair it should not**, or on which `slip declare` silently writes a list other than the one asked for. An over-refusal of a common LLVM shape is a should-fix; say how common it is.

## Read
1. `docs/wp/WP-172.md`, "Stage 2 merge (coordinator, 2026-11-29)": the five follow-ups as ruled. Then neon's follow-up handback on the branch.
2. The Stage 2 review this answers: `/Volumes/AgentWork/slip-helper/.build/review-172/s2/findings.md` (M1, S1–S3, H1, I1–I3, F3–F5, R-M2), with its probes and mutants in `.build/review-172/s2/`.
3. `spec/verify.md` §2.3; `spec/landed/exec/WP-172.md` §4, §8, §9.

## The unit
- PR #53, branch `wp/172-stage2-followup`, head `8a1c723e7`. It holds main `d3740ce0b`, which is current. Neon reports a green full `cargo xtask ci` on that head. That is the gate; do not run it.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172s2`, detached at `8a1c723e7`, with Kiln at the pin `040bc36bf`. It is yours alone.
- The change is `git diff d3740ce0b 8a1c723e7 -- . ':!kiln'`.

## Neon's claims
- **Item 1:** `parse_enumerate_txt` and `validate_enumerate_expect` enforce a 13-code allow-list (the item's 7 and 6 fixture-artifact codes); all 33 `differs` files carry one. `block-extern-in-existing-template` is classified `deliberately-wrong`, with clang AST evidence: the pattern `lf(T)` is an owned candidate under `acme` and the instantiated `lf(int)` fails closed (`derived-changed acme::S<int>::f()::<definition>`); the hand-written `existing.txt` omits `lf(T)` on purpose.
- **Item 2:** `State::Produced` and a parents-first `scope_produced`: a space whose own key a rule produces, and everything under it, is not listed; a descendant that is itself a rule target resets it, so expanding moves (`outer => outer::inner`) still list pre-existing members. H1 gives `verified`. The six chained fixtures need no `unlisted` workaround. Flattening `llvm::cl => llvm` lists neither `llvm::cl` nor `llvm::cl::detail`; I1 `verified`, I2 and I3 `not verified`.
- **Item 3:** `unlisted` on a non-namespace entity whose key parent is not a namespace is refused (F5); `unlisted` or `members` on or beneath a hand-written whole `existing` namespace is refused at any depth, and so is a direct `existing` + `unlisted` conflict (F3, F4). Nothing is written on refusal. A valid `unlisted parent` with a `given child` override still succeeds.
- **Item 4:** `wp172_followup_unlisted_three_and_four_levels_down` kills R-M2.
- **Item 5:** docs fixed.
- 23 variants and 7 mutants, all killed.

## The questions
1. **Item 2 is the one most likely to hide a wrong answer.** A space that is not listed is not checked. Build pairs where `State::Produced` leaves out a space that holds an owned entity which is pre-existing and must be listed, and `slip verify` says `Verified` while a moved entity lands on it or a pre-existing one moves. Cover:
   - a produced space that also held pre-existing owned members before the edit (the rule's target existed already);
   - the reset rule: a descendant that is a rule target and also produced by another rule; two rules whose targets nest the other way round;
   - flattening (`a::b => a`) and expanding (`a => a::b`) with members in both before the edit;
   - a produced space reached through an inline namespace, the unnamed namespace, or a namespace alias;
   - a chain whose order in the table differs from its nesting order.

   Run `slip parse --owned`, `slip declare` and `slip verify` end to end for each. Compile both images with `clang++-19 -std=c++20 -fsyntax-only` where needed.
2. **Item 3.** Are F3–F5 refused on every path: `slip declare` directly, `--existing-list`, and the reduce-side `decide`? Does a refusal write nothing (the `DECL`, the list file and the `existing/` record)? Try:
   - `unlisted` of an enumerator of a scoped enum, a member of an anonymous union, a specialisation, a deduction guide, and a friend;
   - a hand-written whole entry given *after* the `unlisted` line;
   - an `unlisted` under a whole entry that comes from the generated list, not a hand-written one: is that the item's rule, or a new hole?
3. **Item 1.** Read all 33 `differs` reasons. Is each code right for its fixture? Is `block-extern-in-existing-template` truly an artifact? Check neon's AST argument yourself with `clang++-19 -Xclang -ast-dump`. If the generated list would also omit `lf(T)` in a real run, say what `slip verify` then gives. Can the validator be satisfied by a fixture that carries a wrong code?
4. **Item 4 and the old classes.** Re-run the Stage 2 review's probes (`.build/review-172/s2/`) and its wrong-answer probes from Q1. Each must still give the same, correct result.
5. **Mutants.** Re-run neon's 7 and the Stage 2 review's survivors. Add up to 6 of your own aimed at Q1–Q2, for example:
   - the reset dropped;
   - `scope_produced` not inherited by local spaces;
   - the F3/F4 check at depth 1 only;
   - the refusal after the record is written.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
6. **Regressions.** Run, one at a time: `slip_reduce --lib` and `--test existing`; `slip_digest --lib` and `--test rules`; `slip_cli --test enumerate`; `slip_cli --lib`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172s2 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_cli --test enumerate`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-172s2fu`, and remove it at the end by its fully written path.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-172/s2fu/`, then delete the originals by explicit, fully written path. Scratch stores and trees go under your `SLIP_TEST_ROOT`.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths (write every path out in full).
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal tree, the commands and the result;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each Stage 2 review item;
- answers to Q1–Q6;
- the mutation table;
- Kiln findings, each with a standalone reproduction.

Also write it to `/Volumes/AgentWork/slip-helper/.build/review-172/s2fu/findings.md`.
