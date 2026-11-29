# Review of WP-209: out-of-line members in a namespace opening with an existing list (TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are the independent reviewer of WP-209 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-209 fixes WP-172 follow-up F1. Under an `existing` list (the namespace migration: a target namespace that already holds entities in some observer), consider an out-of-line member definition written inside a namespace opening:

```cpp
namespace legacy { struct C { int f(); }; int C::f() { ... } }
```

The digest used to call it not equal, because `decl_scope::lexical()` wrote `written_scope` in the namespace's own view rather than the member's. That over-refusal hits about 660 `llvm/lib` files.

This is trusted base:
- **A wrong `equal` is a wrong answer.** That is, the digest says equal while clang gives the sides different meanings, or rejects one.
- A fix for an over-refusal is exactly where wrong equals come from: the fix makes a view more permissive.

## Read
1. `docs/wp/WP-209.md` on the branch: Scope, Deliverables, and neon's implementation summary.
2. WP-172's follow-ups section in `docs/wp/WP-172.md`: "Stage 1 follow-ups merge", F1, F2, N1–N3.
3. `spec/digest.md` §3.4, `spec/verify.md` §2.1, `spec/digest-kinds.md` §5.7, as amended.
4. The WP-172 re-check that found F1: `/Volumes/AgentWork/slip-helper/.build/review-172/c/findings.md`, with its probes in `.build/review-172/c/`.

## The unit
- PR #46, branch `wp/209-out-of-line-member-scope`, head `8f75812f`. It holds main `9ea48a32`. Neon's full ci is green on it, and that is the gate.
- Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-209`, detached at `8f75812f`, Kiln at the pin `040bc36bf`. It is yours alone.
- The change: `git diff c0185a18 8f75812f -- crates spec docs`, minus main's changes.
- Neon's claims:
  - `Walk::key_namespace_view(d)` (`keys.rs`) climbs `Specialization`/`PartialSpecialization` to its template, and `Scope::Unit(p)` to `entity(p)`, up to the `Scope::Namespace` anchor. It returns `entity_view_res(anchor)` merged with `existing_state.probe_causes`.
  - `Walk::write_ns_in_view` (`ns_refs.rs`) writes the namespace in that view. `lexical()` uses it under `ns_rules()` (when `probe == 0`, not numbering).
  - An audit of 14 scope and namespace reference sites found only `lexical()` wrong.
  - 21 fixtures: 14 equal, 4 differ, and 3 for F2.
  - 7/7 mutants killed (M1, M2a, M2b, M3, and WP-172's R1, R2, R4).

## The questions
1. **Can the member's view hide a real change?**
   - The member's view is what the namespace looks like from the member's entity. Build pairs where the out-of-line definition's *lexical* namespace changes meaning between sides while the member's semantic namespace does not, or the reverse. Each must differ. For example:
     - a definition moved from inside `namespace legacy {}` to another opening;
     - to file scope with a qualifier;
     - into an inline namespace;
     - into a nested namespace that is listed as existing in one observer only.
   - Name lookup inside the out-of-line body uses the lexical scope. Build a pair where that lookup finds a different entity on one side (a name declared in the opening but not in the class's namespace), with clang accepting both sides. It must differ. This is the central wrong-equal risk.
2. **The climb in `key_namespace_view`.**
   - Is every scope kind handled? Check:
     - a member of a local class;
     - a member of a class nested in a class template's partial specialisation;
     - a member template of a member class;
     - an enum member;
     - a friend function defined in the class;
     - a static data member of a template;
     - a deduction guide;
     - a member of an anonymous union inside a class.
   - What does it do when the anchor is not found? It must fail closed, never default to a view.
3. **`probe == 0` and numbering.** The fix applies only when not probing and not numbering. Can a probe pass and the final pass disagree in a way that makes the final digest equal while the probe would have refused? Is the condition the one `spec/digest.md` §3.4 states?
4. **The audit.** Re-audit the 14 sites yourself. For `templ.rs` `expr_nns`, neon argues that the non-R1 form `p->N::~Q()` is invalid in C++20. Is that true for every form that reaches that code (pseudo-destructor names, `typename N::T`, `N::template X<>`)? Is there any other site that writes a namespace in its own view where the member's view applies, such as `using` declarations in a class, or out-of-line definitions of nested namespaces' members through `inline`?
5. **Through macros and `#include`.** Run the equal and differ cases through a macro that writes the whole opening, through a macro that writes only the qualifier, and through a header included inside the opening.
6. **Mutants.** Re-run neon's 7. Add up to 6 of your own aimed at Q1–Q3, for example:
   - the anchor climb stopping at the first class;
   - `probe_causes` not merged;
   - the condition `probe == 0` dropped;
   - `write_ns_in_view` used for every namespace reference.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
7. **Regressions.** Run:
   - `slip_digest`: `--lib`, `--test rules`, `--test equal`, `--test differ`, `--test owned_lists`;
   - `slip_cli --test declare`.

   If those names do not exist, find the targets that run `tests/rules/existing/`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-209 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test rules`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-209`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Check every pair with `clang++-19 -std=c++20 -fsyntax-only` on both sides, and where lookup differs, run it and print what each side calls.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-209/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a pair and clang's result;
- must-fix, should-fix and notes, each with file:line;
- answers to Q1–Q7;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
