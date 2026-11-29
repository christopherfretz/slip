# Review of WP-189: G-pat, a pattern whose definition-context set differs; the operator join (TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are the independent reviewer of WP-189 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-189 builds G-pat on WP-187's relaxed-pair core. When a namespace migration changes the set of declarations that a template's dependent call finds at its definition (unqualified lookup at the definition, [temp.dep.candidate]), the pattern's digest changes. G-pat accepts such a pair only when every instantiation still binds as before.

The parts:
- the operator join (`PatternNode::Oper`; `slip_digest/src/{gpat,relax}.rs`);
- the set-site join of `UnresolvedLookupExpr`/`Fact::Found` with `oper_lookups`/`Fact::Oper`;
- two admissions ruled by the coordinator because Kiln does not yet mark some operators as written:
  - **Option 2, `non_overloadable`:** every operand's canonical type is a non-enum builtin, a pointer, a member pointer, an array or a function;
  - **Option A, `constraint_spine`:** unparenthesised `&&`/`||` reached from the root of a requires-clause or a concept definition through `&&`/`||` only.
- the witness fold, and `RSLT` v4 (`State::VerifiedWithResidue`, `--allow-residue`).

This is trusted base. **The WP's own question is the centre of this review: is there a pair in which a definition-context set differs, the pair is accepted, and some instantiation inside or outside the run binds otherwise? Look outside the `adl_closed` limit.** Such a pair is a wrong answer.

## Read
1. `docs/wp/WP-189.md` on the branch: all of it, with neon's handback and the Stage 0 numbers.
2. The note `docs/design/notes/m4-trusted-base-gaps.md`: §1, the G-pat sections, §6 and §9, as amended.
3. `spec/digest.md` §8.1 and §12, `spec/verify.md` §4, §8, §9.3 and §9.4, and `spec/edits.md` §8.5.
4. WP-187's merge follow-ups in `docs/wp/WP-187.md`.

## The unit
- PR #45, branch `wp/189-m4-v2a`, head `e7b2eb01`. It holds main `c0185a18`. Its gate passed here with main `9ea48a32` merged (`.build/wp189-ci.log`).
- Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-189`, detached at `e7b2eb01`, Kiln at the pin `040bc36bf`. It is yours alone.
- The change: `git diff c0185a18 e7b2eb01 -- . ':!kiln'`, minus main's changes.

## The questions
1. **An accepted pair with a binding change.** Build pairs where the definition-context set changes and some instantiation binds differently, and the pair is accepted. Cover:
   - an instantiation in another TU, or outside the run;
   - an instantiation whose argument's associated namespaces bring in a candidate that beats the one found at the definition. ADL is outside `adl_closed`: what does the limit actually exclude, and what does it let through?
   - a candidate visible at the definition in A and not in B, where overload resolution picks it only for some template arguments (`int` against `long`);
   - a using-declaration or using-directive at the definition;
   - hidden friends;
   - operators found by ADL against operators found at the definition (`a + b` in a template, with a namespace-scope `operator+` that the migration moves);
   - rewritten operators (`!=` from `==`, `<=>`);
   - `swap`/`begin`/`end` customisation points;
   - a dependent call inside a lambda in a template;
   - a dependent call in a default argument;
   - a dependent call in a `requires`-clause.

   For each, compile both sides with `clang++-19 -std=c++20` and print which function each instantiation calls.
2. **Option 2 (`non_overloadable`).** It admits an operator when every operand's canonical type is a non-enum builtin, a pointer, a member pointer, an array or a function. Can a user-defined operator still be selected for such operands? Try:
   - a pointer to a class type with a namespace-scope `operator+(T*, int)`. That declaration is ill-formed, because an operator needs a class or enum parameter; confirm that clang rejects it.
   - a conversion operator on a class that the canonical type check never sees;
   - `nullptr_t`;
   - arrays of class type;
   - an operand whose type is a typedef of an enum, `auto`, or `decltype(enum value)`, which the check must unwrap;
   - built-in candidates for `operator->*`, `operator,` and `operator&&`.

   Also check that the counter `digest.relax.sites.non_overloadable` counts exactly what is admitted.
3. **Option A (`constraint_spine`).** It admits `&&`/`||` reached from the root of a requires-clause or concept definition through `&&`/`||` only. Check:
   - that a parenthesised spine, `!`, a fold or a lambda requires-clause stays strict;
   - that an atomic constraint holding a user-defined `operator&&` on a class (`requires (A{} && B{})`) is not admitted. Parentheses make it atomic. Without parentheses, does the grammar make it a conjunction?
   - nested requires-expressions, and `requires requires`;
   - a concept whose definition is only `C1<T> && C2<T>`;
   - trailing requires-clauses on member functions of class templates.
4. **The witness fold and `RSLT` v4.**
   - Is `VerifiedWithResidue` reachable only under `--allow-residue`?
   - Is a reader of `RSLT` v3 refused on v4?
   - Can a `Mismatch` shard be folded away by a `Verified` shard for the same `(pattern, site_index)` from another observer?
5. **Stage 0's numbers.** 10,251 of 10,251 stdlib set sites are admitted, with 0 not admitted. Sample 10 of the `joined`, 5 of the `non_overloadable` and 5 of the `constraint_spine` admissions, and check each by reading the source. An admission that is wrong is a wrong answer.
6. **Mutants.**
   - Re-run M1–M20, O1–O4 and A1a–A3.
   - Add up to 8 of your own aimed at Q1–Q4, for example:
     - Option 2 admitting an enum through a typedef;
     - Option A not cleared by a `ParenExpr` one level down;
     - the witness fold keyed by pattern only.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
7. **Regressions.** Run `slip_digest --lib` and its `gpat` tests, the relaxed-pair tests in `slip_verify`, `slip_model --test formats`, and `slip_cli`'s verify tests. Find the names in the handback.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-189 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test gpat`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-189`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-189/`, then delete the originals by explicit path.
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
