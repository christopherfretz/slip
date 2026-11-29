# Targeted re-check of WP-178 fix round 2 + WP-177 follow-ups (migration fixtures), a neon-agent PR

(model: opus; 2026-11-29)

You are re-checking fix round 2 of WP-178 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-178 is the second set of namespace-migration fixtures under `tests/transform/migrate/` (design `docs/design/09-namespace-migration.md`). A fixture is an oracle: a wrong `post/` or `expect.txt` means a correct engine fails, and a case whose named wrong edit compiles means a wrong engine passes.

Read the FR1 re-review first: `/Volumes/AgentWork/slip-helper/.build/review-178/b/findings.md`, with probe scripts in `.build/review-178/b/probes/` (`zz_compile.py`, `zz_refs2.py`/`zz_refs2_lib.py`, `zz_wrong.py`/`zz_wrong_extra.py`, `zz_form.py`). It found:
- **W-A** `two-view`: post-image qualifies `dep_val(d)`, which R6a (i) keeps. RULED (b): make the call non-ADL (e.g. `dep_val(int)` called as `dep_val(d.v)`), which R4 qualifies.
- **M-A** `operator-r6c-coroutine` and `operator-r6c-defaulted-comparison`: the named wrong edit compiles; add a staying user.
- **S-A..S-C** and notes (N-*); 09 rulings since on main `c9c9b043` (U2 byte form, templates pinned bare, §20 order, udl packages).
- WP-177's follow-ups folded into this round: SF-A refuse-set equality, SF-B clang-less skip, N-1..N-5 (see WP-177's Merge section in `docs/wp/WP-177.md`).

## The unit
- PR #29, head `e8cd8bed` (holds main `96ffa2ad`). Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-178b`, detached at `e8cd8bed`, yours alone. The coordinator gates the full ci separately.
- The round: `git log --oneline 4a61749a..e8cd8bed`, and `git diff 4a61749a e8cd8bed -- tests/transform xtask docs/wp spec` minus main's changes.
- Neon's claims: all FR2 items fixed; a variant sweep (`0021cd81`, 6 tests in `xtask/tests/transform.rs`: include/read-only/missing headers, macro expansion, template instantiation, unnamed/inline namespace, nesting/multi-file, both orders), 0 bugs found; all 200 `migrate` fixtures audited; 5/5 harness mutants killed (M1 SF-A extra refusal, M2 `state: refused` requires `refuse(`, M3 `--clang-lint` filter, M4 `stderr:` prefix strip, M5 `col > 0`).

## The questions
1. **W-A and M-A closed?** Re-derive `two-view`'s new post-image from 09 (R2/R4/R6a): is every edit 09's minimal edit? Re-run `zz_refs2` on it. For both M-A cases, does the named naive edit now fail to compile (clang-19, the case's `-std`) while `post/` compiles clean?
2. **Wrong-edit table.** Re-run `zz_wrong.py` + `zz_wrong_extra.py` over the changed and added cases. Every named wrong edit must be caught by something stronger than bytes alone (or the case says why bytes are the intended check). List any UNNOTICED.
3. **Whole-area sweep.** `zz_compile.py` (every `pre/` and overlaid `post/`, every configuration, `-Wall -Wextra -pedantic`) and `zz_refs2.py` over all cases; `cargo xtask transform --only migrate` and `--clang-lint --only migrate`. Report counts and anything new.
4. **S-A..S-C, N-*, 177's SF-A/SF-B/N-1..N-5:** each closed or open, with evidence. Check the harness changes for SF-A/SF-B (refuse-set equality; skipping clang-less) by reading them and by one mutant each of your own.
5. **Neon's sweep tests:** do they test the harness for real (would they fail on a wrong harness), or only restate it? Re-run 2 of neon's 5 mutants and up to 4 of your own aimed at the harness changes.
6. **Form.** `zz_form.py`: every § in `why.md` in `spec:`; pin entries and order per 09's rulings in `c9c9b043`; refusal anchors per §11.2.

## Method
- Narrow commands only, e.g. `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-178b && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo xtask transform --only migrate`, `cargo test -p xtask --test transform`.
- One cargo command at a time. Long commands run in the background; wait with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Probes and outputs go under `/Volumes/AgentWork/slip-helper/.build/review-178/c/`; work on copies of fixtures there, not in the worktree. Mutants: one at a time, revert each with `git checkout -- <file>`.
- `git status --short` must be empty at the end, apart from `kiln`.
- Any work directory: a private `SLIP_TEST_ROOT` under `/build/slip-helper/` (remove it after).

## Host rules
- Source env.sh in the same command as cargo. No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.

## Final message
Findings ranked: wrong-oracle (a correct engine fails, or a wrong engine passes unnoticed); must-fix; should-fix; note. Each with file:line, a reproduction and a fix. Include each item's status (closed/open) and the wrong-edit and mutation tables. Write the same text to `/Volumes/AgentWork/slip-helper/.build/review-178/c/findings.md`; if writing is refused, put the whole text in your final message.
