# Review of WP-197: the declared writer (M4-V1; TRUSTED BASE)

(model: opus; 2026-11-29)

You are the independent reviewer of WP-197 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

The namespace migration's plan (WP-175's facts, fold and basis) says which entities move from `legacy` to the new root, which stay, and which already live there. WP-197 writes that plan as the declared lines, `relocate`, `kept` and `existing`, that `slip verify` reads. This is the step that lets a migration be checked at all. It is on the critical path to the operator's goal: the migration on real LLVM code.

This is trusted base. **A wrong answer is any line written, or left out, that:**
- lets a mover verify without moving;
- lets a moved entity's binding change go unreported;
- makes a correct stayer a finding.

Failing closed is acceptable; count each case and say how common it is in LLVM.

The implementer was an Opus agent here. Treat its claims as claims.

## Read
1. `docs/wp/WP-197.md`: the scope, the deliverables, the coordinator's STOP ruling (D0, fact kind 7), and the handback.
2. `spec/migrate.md` §2.2 (kind 5 and kind 7) and the new §8; `spec/landed/verify/WP-197.md`.
3. `spec/verify.md` §2.1 and §9.2, which say what `kept` and `existing` mean to `slip verify`.
4. `docs/design/09-namespace-migration.md` §3.3 (the stay set S1–S7) and §5.
5. The implementer's brief and scratch: `.build/impl-197/`.

## The unit
- Branch `wp/197-declared-writer`, head `b9abaa5e2`.
- It is stacked on WP-175 round 6 (`5ffffd25`), plus a merge of main `d3740ce0`. WP-175 is still in fix rounds here: round 7 is pushed (`a8fa76f88`) and round 8 is running.
- So review the writer and the D0 change, not WP-175's own code.
- The change: `git diff 9319ad80c b9abaa5e2 -- . ':!kiln'`.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-197`, detached at `b9abaa5e2`. It is yours alone.
- The coordinator gates the unit after it is merged with WP-175's final round.

## The questions
1. **`kept` (the stay set as lines).** `kept` is the stay set minus the entities that are a dependency's in every observer and never owned or seen only by inclusion.
   - Build multi-TU trees where the writer leaves out a `kept` line that `slip verify` needs, so that a stayer becomes a finding or a mover is excused. Cover:
     - an S1 entity owned in one observer only;
     - an entity seen only by inclusion in one TU and owned in another;
     - a stayer whose only use is in a template instantiated in one TU;
     - an S7 class template and its specialisations;
     - a pinned class with out-of-line members in another file.
   - Build trees where the writer writes a `kept` line it should not: a mover's key, a key that is a mover's in one observer and a stayer's in another.
   - `kept_beside_mover` refuses a kept key that is also a mover's raw key. Is "raw key" the right test? Try a local entity of the same key in two files, one moving and one staying.
2. **D0, fact kind 7.**
   - Is `only_by_inclusion` computed by the same code as `owned.rs` (no second implementation)?
   - Is the fold's OR right when observers disagree?
   - Does an old blob without kind 7 read as "never only by inclusion", and can that make a stayer a finding or excuse a mover? Is `FACT_BLOB_FORMAT` still right?
   - The fallback-key entries cannot carry kind 7. The implementer says this fails toward a finding. Check it.
3. **Residents (`existing`).**
   - Program-wide by key, local by key and file. Can a local resident be listed program-wide, or the reverse, in any shape? Try:
     - a `static` function in a header included by two TUs;
     - an unnamed namespace in a header;
     - an inline variable;
     - a resident in a header included by an owned file and a read-only file.
   - `keyed_in_namespace` (kind 5) now drops class members and specialisations. Can it drop a namespace member that must be listed? Try:
     - an inline namespace;
     - an enumerator of an unscoped enum at namespace scope;
     - a friend first declared in a class;
     - a `using` declaration in the target namespace.
   - Collisions: S5 is not in the fold yet, so the writer takes `Collisions`. Is refusing `NotChecked` plus residents plus movers enough? Can a resident that collides with a mover in one view only get through?
4. **The names reader and the text.**
   - `entity_names` fails closed on two names for one key. Can two keys share one name, so that the text resolves to the wrong entity? Try overloads, a function and a variable template of one name, and the same name in two unnamed namespaces.
   - Function templates and kept entities whose signature names a mover give text that `slip declare` refuses. The `Declared` itself is exact. Who consumes the text, and does every consumer read it back and compare? If any consumer uses the text without reading it back, that is a finding.
5. **`extern "C"`.** A declared-only `extern "C"` function in owned code makes the fold refuse (`unit_unknown`). Re-run that case on WP-175 round 7's head (`a8fa76f88`; check it out in a scratch copy of your worktree if you need to, under your test root, and remove it after). Is it still refused after round 7's `is_unit` and linkage work? Say what the writer then does.
6. **Interface for 08 (`declared_as`).** Does `None` mean exactly "no line declares it"? Check an alias, a using-declaration and a redeclaration in another file.
7. **Mutants.**
   - Re-run the implementer's 13.
   - Add up to 8 of your own aimed at Q1 to Q4, for example:
     - kind 7 read but never written for headers;
     - `kept` computed from one observer only;
     - the local/program-wide choice made by the first file seen;
     - `entity_names` keeping the first name;
     - `keyed_in_namespace` dropping inline namespaces.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
8. **Regressions.** Run, one at a time:
   - `slip_reduce --lib`, `--test fold`;
   - `slip_refactor --test relocate_fold`, `--test relocate_render`;
   - `slip_model --test migrate`;
   - `slip_cli --test declare`, `--test declared_writer`, `--test pitfalls`;
   - `slip_verify --lib`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-197 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_cli --test declared_writer`.
- Check every C++ tree with `clang++-19 -std=c++20 -fsyntax-only`, and link the multi-TU ones where the claim is about a definition.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-197r`, and remove it at the end by its fully written path.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-197/`, then delete the originals by explicit, fully written path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base (once stacked on WP-175's final round), or not;
- wrong answers, each with a minimal tree, the lines written, the commands and the result;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- answers to Q1–Q8;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
