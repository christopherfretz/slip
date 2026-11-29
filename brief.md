# Re-check of WP-175 fix round 6 (M4-F2: raw facts, the fold, the basis; TRUSTED BASE)

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-175 extracts per-TU facts and folds them into the namespace-migration plan (`docs/design/09-namespace-migration.md`). The plan decides which openings move whole, which split into runs, and what stays.

This is trusted base, and it is the operator's first real use case. **A wrong answer is a plan that moves a stayer, wraps a stayer inside an opening it does not see, or splits code so it no longer compiles.** An over-refusal of a common LLVM shape is a should-fix; say how common it is.

## Read
- `docs/wp/WP-175.md`: "Fix round 5" and "Fix round 6 (Opus implementer, 2026-11-29)", with their variants and mutation tables.
- **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-175/f/findings.md`:
  - MF-F1 / WF1: a namespace opened in one included header and closed in another;
  - SF-F1: conflicting bounds;
  - SF-F2: H1, H2 and H6;
  - SF-F3: the per-round assertion.

  Its probes are in `.build/review-175/f/`.
- The round's scratch, mutant specs and logs: `.build/impl-175-fr6/`.
- `09` §5.3, `spec/migrate.md` §2.2, §4.3 and §4.4, as amended.
- The render harness: `crates/slip_refactor/tests/relocate_render.rs`.

## The unit
- Head `5ffffd25`, on neon's branch `wp/175-facts-fold-basis`. The round's commits are `f9091278` and `5ffffd25`; `d1677126` merges main `96c95f0b`.
- Review the round with `git diff 3a66b6ec 5ffffd25 -- crates spec docs`, minus main's changes.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c`, detached at `5ffffd25`. It is yours alone.
- The coordinator gates it separately.

## The implementer's claims
- **MF-F1, the extract (`members.rs`).**
  - A namespace under `--from` whose extent or body spans inclusions is "foreign".
  - Its enclosing opening gets a `foreign_opening` barrier (code 6) over the part of its text in that file. Every opening inside it gets a barrier over its whole body.
  - Code 6 stays in `FACT_BLOB_FORMAT` 1, because older readers reject unknown codes.
- **MF-F1, the fold.** A marked opening sends its root through MF-E1's path: `include_split` at the root, and the root kept whole. This is unconditional; an all-mover root holding a foreign namespace is pinned whole too.
- **The implementer's reading, which it asks you to check.** "Not recorded as direct members" was read as "not at their own spans". The foreign namespace's units are recorded at the one shared span, so the fold pins them together.
- **The mirror of WA3.**
  - `FoldError::MoverUnknown` is raised for an owned mover that no members fact records.
  - Ownership entries of kind specialisation, partial specialisation and deduction guide are exempt from the check, because class members of those kinds have their class as their unit.
  - A root written by headers fails closed in the extract, for every kind, including the exempt ones.
- **SF-F1.** Conflicting bounds at one offset merge into their union. If the root's subtree has a stayer, that is a nesting split at the root; otherwise the opening moves. `BadBlob` is gone.
- **SF-F2.** H1 and H6 are killed. H2 is argued equivalent: with proper nesting the second check implies the first, and improper nesting comes only from conflicting bounds, which SF-F1 now flags.
- **SF-F3.** Done; E2 is killed.
- 84 variants: 7 forms × 12 cases, every image compiled.
- **Its own open point:** in one file, `#ifdef O` / `namespace other {` / `#endif` around `namespace legacy {` is not recorded as a view. MF2 only covers an enclosing namespace in an includer file. This may be an existing wrong answer, and it was not probed.

## The questions
1. **Is WF1 closed as a class?** Re-run re-check f's probes (`zzf_wf1_*`, `zzf_q1f_*`), then go past them:
   - an opening spread over three files (`open.h` opens `legacy {`, `mid.h` opens `detail {`, `close.h` closes both);
   - a close in a header and an open in the main file;
   - an opening spread through a `.inc` file included in the middle of a body;
   - an open header included under `#if` in one TU only;
   - a `BEGIN` macro defined in one header and an `END` macro in another;
   - a foreign opening at file scope next to a normal `legacy {` in the same file;
   - an `extern "C++" {` or `extern "C" {` block that spans files and holds a `legacy` opening.

   Compile every reading's pre and post image with `clang++-19 -std=c++20 -fsyntax-only` (through the harness, plus at least four by hand).
2. **The implementer's reading, and the exemption.**
   - Recording the foreign namespace's units at one shared span: can the fold then move part of that span, or wrap it?
   - The `MoverUnknown` exemption for specialisations, partial specialisations and deduction guides: can a real namespace-scope unit of those kinds, one that is not a class member, move with no members fact and be missed? Try `template <> void legacy::f<int>()` at file scope, a partial specialisation of a `legacy` class template in another namespace's file, and a deduction guide declared in the main file for a header's class template.
   - Can ownership and members be told apart well enough to narrow the exemption? Propose a narrower rule if you see one.
3. **The cost of the conservative rule.** An all-mover root that holds a foreign namespace is pinned whole. How common is the `open.h`/`close.h` pattern in LLVM, libc++ and the migration's target, for example `_LIBCPP_BEGIN_NAMESPACE_STD`-style macros and `ABSL_NAMESPACE_BEGIN`? Read the corpus sources and grep; no corpus run. Is it a header pair, or a macro in one file? Only the pair is affected.
4. **SF-F1.** Merging conflicting bounds into their union: can the union cover a stayer that neither bound covered? Can it cross a file boundary? Re-run the reviewer's three-TU shape and two variants of your own.
5. **The open point.** Probe it: in one file, `#ifdef O` / `namespace other {` / `#endif` around `namespace legacy {`, with two TUs, one defining `O`. Is the plan wrong (a wrapped stayer, an image that does not compile), or does it fail closed? If wrong, give the minimal reproduction. That would be must-fix for the next round.
6. **H2.** Check the equivalence argument, or kill H2.
7. **Mutants.**
   - Re-run N1–N5, E1–E4, F1–F9, G1–G7 and H1–H6.
   - Add up to 6 of your own aimed at Q1, Q2 and Q5. For example:
     - the foreign check looking at the body only, or the extent only;
     - the barrier set on the outermost opening only;
     - the exemption widened to all kinds;
     - the union taken over one TU's bounds only.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
8. **Regressions.** Run:
   - `slip_reduce --test fold`;
   - `slip_refactor --test relocate_fold` and `--test relocate_render`;
   - `slip_model --test migrate`;
   - `slip_cli --test pitfalls`;
   - `slip_digest --lib`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_refactor --test relocate_render`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-175g`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-175/g/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal tree, the policy and every reading's images;
- must-fix, should-fix and notes, each with file:line;
- the status of each of re-check f's items;
- answers to Q1–Q8;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
