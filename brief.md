# Re-check of WP-106 fix round 2 (type rows needing templates and expressions; TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. `slip_digest` is the trusted base. A wrong `equal` between two different types is the worst defect here: the type digest is in every signature, every overload key and every reference. **A wrong `equal` is a wrong answer.**

Read the second review first: `/Volumes/AgentWork/slip-helper/.build/review-106b/findings.md` (WA1–WA3, MF1, SF1–SF5, notes, the mutation table, Kiln findings). Its probes are in `.build/review-106b/` (`probes/`, `cpp/`, `mut/`, `tools/`, `probe_list.txt`). For background, the first review is `.build/review-106/findings.md`.

## The unit
- PR #21, neon head `d727c332`, which holds main `9fc7a123`.
  - The coordinator merged main `43cec8fc` on top as `388a295c`, which is what is gated.
  - Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b`, detached at `388a295c`. It is yours alone. The coordinator gates the full ci separately.
- The fix round is `8e26164e` (FR2 fixes) plus `c4ff5661` (neon's variant sweep). See `git log --oneline c7f60e71..d727c332` and the diff minus main's changes.
- Read `docs/wp/WP-106.md` (FR2 section), `spec/landed/digest/WP-106.md`, `spec/digest-kinds.md` §4 and `spec/digest.md` §8.
- **Neon's claims, to check rather than trust:**
  - **WA1:** `Walk::in_profile_first` is removed, and `lost_sugar_expr_cause` is memoised per `ProfileId`.
  - **WA2 + MF1:**
    - `push_expr_scan` is rebuilt on `ExprArena::children_into` and Kiln's typed accessors.
    - `push_stmt_scan` and `push_decl_scan` are exhaustive.
    - The `_Generic(T, …)` panic is gone.
    - GenericSelection, Choose, StmtExpr, Lambda and Coawait are fixed.
  - **WA3:** `Atomic`, `ExtQual` and `DependentAddrSpace` count as qualifier-bearing, and non-dependent sugared types are scanned.
  - **SF1–SF5:** done.
  - **Sweep:** four further missing-scan bugs were found and fixed:
    1. `keys.rs` function discriminators read the canonical type across `#include`.
    2. Default template arguments are canonicalised in `templ.rs` `decl_maps`.
    3. A resolved `DeclRefExpr`/`MemberExpr` qualifier or template args are skipped in bodies.
    4. Keyed requires-clauses in `expr_profile.rs` skip many forms.
  - 14 variant pairs, and 22 + 2 + 4 mutants killed.

## The questions
1. **Closure.** Is each of WA1–WA3, MF1 and SF1–SF5 closed?
   - Re-run your predecessor's probes.
   - Then go past them. **The bug class is "a type-bearing position that the lost-sugar scan or the type key never visits, so sugar that changes meaning is canonicalised away"**, together with "a memo that keys on less than the result depends on".
   - Find positions neon's four sweep bugs suggest are still missing, for example:
     - explicit specialisation and instantiation heads;
     - deduction guides;
     - `noexcept` expressions;
     - `decltype` in a base specifier or using-declaration;
     - alias templates;
     - concept definitions;
     - NTTP types;
     - lambda captures and their init types;
     - structured bindings;
     - `sizeof...`;
     - fold expressions;
     - attributes carrying types (`alignas(T)`);
     - designated initialisers;
     - coroutine promise types;
     - friend declarations;
     - enum underlying types;
     - bit-field widths.
   - Check each probe pair with `clang++-19 -std=c++20 -fsyntax-only` on both sides, and decide by clang what the types are.
2. **Sweep fixes.** Are neon's four sweep fixes right, and complete for their own class? In particular, does the `redecls_of` scan in `keys.rs` fail closed when redeclarations disagree?
3. **Determinism.** Is the memo order-independent? Use the both-orders pairs, and add your own over `#include` order and declaration order.
4. **Cost.** Measure a release-free cost proxy: `slip_digest` test wall times before (`c7f60e71`) and after. If the new exhaustive scans visit nodes more than once (no DAG dedupe), say so.
5. **Mutants.**
   - Re-run your predecessor's mutants and neon's 4 sweep mutants.
   - Add your own on each new scan arm and on the memo key.
   - Revert each with `git checkout -- <file>`.
6. **Regressions.** Run the `slip_digest` targets (`--lib`, `--test indeterminate`, `--test tables`, `--test differ`, `--test equal`) and `slip_cli --test pitfalls`.

## Method and host rules
- `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p <crate> …` in the same command, with a private `SLIP_TEST_ROOT=/build/slip-helper/zz-106c` (remove it at the end).
- Run one cargo command at a time. Long commands run in the background, and you wait on them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running.**
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths. No `git stash`, no commits, no push, no hard links, no release builds. Never run a test binary bare.
- Probes copied into the worktree get the prefix `zz_` and are deleted by explicit path at the end. Leave the worktree clean at `388a295c`.
- Keep artefacts in `/Volumes/AgentWork/slip-helper/.build/review-106/c/` (`probes/`, `cpp/`, `mut/`, logs).

## Final message
This is your findings document, as text, since you cannot write it:
- the verdict (merge as trusted base or not);
- wrong answers, each with a minimal reproduction and clang's ground truth;
- must-fix, should-fix and notes;
- answers to Q1–Q6;
- the mutation table;
- the variant pairs you added, with results;
- Kiln findings, each with a reproduction.
