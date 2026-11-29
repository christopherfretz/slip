# Review of WP-188: G-str, an edited argument that is also stringised; `OVLY` 2 (TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are the independent reviewer of WP-188 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-188 builds G-str on WP-187's relaxed-pair core. Macros such as gtest's `EXPECT_EQ(a, b)` and `assert(e)` both substitute an argument and stringise it (`#e`). Requalifying the argument changes the string. With G-str, `slip verify` accepts exactly the string change the edit explains:
- claim kind 1 only;
- the note `strings_changed`;
- `--strict-strings`;
- `OVLY` 2 in `slip_model`/`slip_apply`, whose reader and guard are trusted base.

This is trusted base. **The WP's own question is the centre of this review: can a string change that the edit does not explain be accepted, or can an accepted string hide a binding change?** Either is a wrong answer.

## Read
1. `docs/wp/WP-188.md` on the branch: all of it, with neon's handback.
2. The note `docs/design/notes/m4-trusted-base-gaps.md`: §1 (the core), §4 (G-str), §5, §6.3 (the cases and the mutations) and §8 (KG1, KG5).
3. `spec/edits.md` §7.1 and `spec/verify.md` §4, §4.4, §5.3, §6, §7.1 and §8, as amended.
4. WP-187's merge follow-ups (`docs/wp/WP-187.md`, "Merge"), which are deliverable 0.

## The unit
- PR #44, branch `wp/188-gstr-ovly2`, head `f1cf4787`. It holds main `c0185a18`. Its gate passed here with main `9ea48a32` merged (`.build/wp188c-ci.log`).
- Worktree `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-188`, detached at `f1cf4787`, Kiln at the pin `040bc36bf`. It is yours alone.
- The change: `git diff c0185a18 f1cf4787 -- . ':!kiln'`, minus main's changes. Use `git log --first-parent` to find neon's commits.

## The questions
1. **An unexplained string change accepted.** Build pairs where:
   - the string changes in a way that no edit explains: a second argument, an argument that is not edited, or a change of white space or comments inside the argument;
   - the edit explains one occurrence but the string holds two (`#define S(x) #x #x`, `EXPECT_EQ(a, a)`);
   - the stringised text and the substituted text come from different macro arguments;
   - the argument is stringised through a second macro level (`#define STR(x) #x`, `#define XSTR(x) STR(x)`), which stringises the *expansion*, not the written tokens;
   - `#__VA_ARGS__`, `__VA_OPT__`, and `#` applied to a parameter that is also pasted with `##`;
   - a stringised argument that is itself a macro name (`assert(FOO)`), and one that holds a string literal or a raw string;
   - `L#x`, `u8` prefixes, or a stringised argument concatenated with another literal.

   Each must be strict or refused unless the string change is exactly the edit's.
2. **An accepted string that hides a binding change.** The string changes as the edit says, but the substituted copy of the argument binds to a different entity than the edit intends. For example:
   - the edit requalifies `a` to `n::a` inside `EXPECT_EQ`, and in the expansion's context `n::a` finds another entity;
   - ADL changes;
   - a using-directive inside the macro body.

   The string is explained, but the binding must still be checked by the core. Show that it is, or give the pair.
3. **The §4.2 conditions and KG1/KG5 interims.**
   - "A literal that is not one made token is strict." Try literals that are split by a line splice, made from `#` plus concatenation, or through `_Pragma`.
   - "The stringised argument is rebuilt from its tokens." Is the rebuilt text exactly clang's (§[cpp.stringize]: white space collapsed to one space, `"` and `\` escaped inside string and character literals)? Compare with `clang++-19 -E` on at least 20 arguments.
   - "A markable span is exactly one written reference with key K." What about a span holding a template-id, a qualified name with its own `::` prefix, or an operator name?
4. **`OVLY` 2.**
   - Is the reader's guard trusted-base quality: version, bounds, overlap, and order?
   - Can a malformed or forged overlay make `verify` accept? Try truncation, an overlapping span, a span outside the file, and a span on another file.
   - Is an `OVLY` 1 reader refused on version 2, and the reverse?
5. **Deliverable 0** (WP-187's follow-ups S1, S2, the V case, N-a, N-b, N-c). Is each done as the merge section asked?
6. **Mutants.** Re-run every mutant in the note's §6.3 list and neon's table. Add up to 8 of your own aimed at Q1–Q4. Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
7. **Regressions.** Run the targets that carry the §6.3 pairs and the relaxed core, `slip_model` and `slip_apply` overlay tests, and `slip_digest --lib`. Find their names in the handback.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-188 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_verify --test <target>`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-188`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Check every pair with `clang++-19 -std=c++20 -fsyntax-only` on both sides, and `-E` where the string matters. Where binding matters, run it and print.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-188/`, then delete the originals by explicit path.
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
