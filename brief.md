# Re-check of WP-174 fix round 4 (insertion claims, decision 7; TRUSTED BASE)

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end. WP-174 adds insertion claims to edit sets (EDTS v3 §2, SHRD section 38). Decision 7 says an insertion lands byte-for-byte the same whether its anchor is reached through the root spelling or through a copy (a macro or `#include` copy).
- Code: `crates/slip_apply/src/{build,compose}.rs`, `crates/slip_model/src/{edits,landings}.rs`, `crates/slip_reduce`.
- Spec: `spec/edits.md` §4.2, §6.2, §7.1.

**A wrong answer** is any of these:
- an applied edit whose text clang reads differently from what the claim says;
- an insertion lost;
- an obligation missing or with the wrong range;
- root and copy that differ in tokens or order;
- a shape §7.1 says is refused or identical that is not.

Over-refusal of a shape real refactorings produce is a should-fix (say how common it is).

## Read
- `docs/wp/WP-174.md`: "### Fix round 3" and "### Fix round 4 (Opus implementer, 2026-11-29)", with their variants and mutation tables.
- **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-174/d/findings.md` (WA-1 to WA-3, SF-1 to SF-4, N-1, N-2). Its supporting files are in `.build/review-174/d/`:
  - the probe `zz_review174d_apply.rs`;
  - `tokcmp.py` and `tokdiff.py`, the 2,992-case differential;
  - `clang-out/`;
  - `mut3d.py`, `mut4d.py`, `mut5.py`.
- The round's scratch and mutants: `.build/impl-174-fr4/` (`mut6.py`, `mut7.py`, `muts/`).
- `spec/edits.md` §4.2 and §7.1 as amended.

## The unit
- Commit `98552710` on `wp/174-fr3`: FR4 `b3847226` plus my clippy fix. Its full gate with main merged is green (`.build/wp174fr4b-ci.log`).
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d`, detached at `98552710`. It is yours alone.
- Review the round with `git diff 620aca8b 98552710 -- crates spec docs`, minus main's merge `1154aa75`.

## The implementer's claims
- **MF-1:** runs that meet across only spaces and tabs become one run, in `(at, side, rank)` order. Its own decision: a header's insertion carried by a copy that meets the including file's own insertion is refused.
- **MF-2:** a copy may move an insertion only across spaces and tabs outside comments and literals. A new §4.2 rule refuses any token or literal between the offset and the bound token, and any offset inside a comment, a literal or a token. §7.1 has no exceptions left.
- **SF-1:** `#`, `%:` (also through a splice) and `??=`. `%:%:` at line start is treated as a directive.
- **N-2:** refuse. A run that would start a line beginning a directive, or an `import`/`module`/`export` line, is refused. Import and module lines count as directives everywhere.
- Four existing expectations changed; two of them were real wrong answers (a spliced `//` uncommented; a `??/` comment under trigraphs).
- The differential gives 0 copy images that differ from the root, and 0 token mismatches.
- Two equivalent mutants, F7 and C2''.
- Its own caveat: apply trusts that the bound token's range is a whole token, and does not check that a multi-character punctuator is complete.

## The questions
1. **Are WA-1 to WA-3, SF-1 and N-2 closed as classes?** Re-run re-check d's probes and the differential. Then go past them:
   - **meeting runs:**
     - runs that meet across a line splice, across a `/**/`, or at a copy edge shared by two copies of different files;
     - a `before` of one claim and an `after` of another at the same `at` with equal ranks;
     - the merged run's `(at, side, rank)` order compared with the order the claims list them in, when `rank` ties;
   - **the §4.2 gap rule:**
     - a bound token that is a multi-character punctuator (`>>` split by a template close, `<=>`, `->*`, `...`);
     - a bound token produced by `##`;
     - a bound token inside a raw string's delimiter;
     - an offset between the two characters of a digraph;
     - an offset inside a UCN or an extended identifier;
     - an offset inside a header name `<a b.h>`;
   - **directive and module line starts:**
     - `import` after `export` across a splice;
     - `module` as an identifier (`int module;`), which must not be refused;
     - `export` alone;
     - `#` inside `_Pragma("…")`;
     - a run ending just before `%:` inside a string;
     - `import` in a header unit;
     - `#` after a `/* */` comment at line start.

   Compare with `clang++-19 -std=c++20 -E` and `-fsyntax-only`, and with `-std=c++14 -trigraphs` for trigraphs.
2. **The implementer's own decision (header copy meets includer).**
   - Is refusal right, or does it refuse something real refactorings need? An example is the namespace migration inserting `namespace acme {` at the top of a header and `using` lines in an includer.
   - Count how often the shape arises in the migration's planned edits (09 §15.3's two insertions). Read 09; no corpus run is needed.
3. **The caveat.** Can a bound token's range that is not a whole token reach apply from the script API or the reducer? If yes, is it a wrong answer? Try a range that ends inside `>>` or `<=`.
4. **The changed expectations.** Read the four changed tests. Is each change a fix, or a test bent to pass? The old root output change in white space only (`int g = 1;  \n`): is it byte-identical between root and copy, and does §7.1 describe it?
5. **Mutants.**
   - Re-run F1–F19 (`mut6.py`), `mut7.py`, and the reviewer's D1–D8 ports.
   - Confirm F7 and C2'' are equivalent, or kill them.
   - Add up to 6 of your own aimed at Q1–Q3, for example:
     - the merge across white space also merging across a splice;
     - the gap rule's comment check off;
     - `module` treated as a directive keyword in any position.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
6. **Regressions.**
   - `slip_apply`: `--lib`, `--test insertions`;
   - `slip_model`: `--lib`, `--test insertions`;
   - `slip_reduce --test insertions`;
   - `slip_cli --test insertions`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-174d && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_apply --test insertions`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-174e`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-174/e/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge, or not;
- wrong answers, each with a minimal reproduction and clang's result;
- must-fix, should-fix and notes;
- the status of each of re-check d's items;
- answers to Q1–Q6;
- the differential counts;
- the mutation table;
- Kiln findings, each with a reproduction.
