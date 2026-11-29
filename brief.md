# Review of WP-172 Stage 2: the `existing` enumeration, `slip declare`, staleness (TRUSTED BASE), a neon-agent PR

(model: opus; 2026-11-29)

You are the independent reviewer of WP-172 Stage 2 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

In the namespace migration (`docs/design/09-namespace-migration.md`), the `existing` entries of a `DECL` name owned entities that are already in the target namespace. Stage 1 made `slip parse --owned` publish per-TU owned lists. Stage 2 adds:
- a pure enumeration (`crates/slip_reduce/src/existing.rs`) that turns those lists into `existing` and `existing_local` entries;
- `slip declare`'s lines `enumerate`, `members` and `unlisted`, and `--existing-list`;
- the staleness record `<store>/existing/<declared id>`, which `slip verify` checks;
- fail-closed incomplete owned lists, which WP-180 required.

**The centre of this review is any path on which `slip verify` says `Verified` for a pair it should not.** That covers:
- a generated list that counts a moved entity as existing (the design notes' "What a wrong list does" claims every such case fails closed; test that claim);
- a stale, partial or other-run list that is used without an error;
- `slip declare` writing a shorter list instead of failing when data is missing;
- forming the lists changing the walk, so that a digest changes.

Each of these is a wrong answer. An over-refusal of a common LLVM shape (a correct migration reported as not verified, or `slip declare` failing on healthy input) is a should-fix; say how common it is.

## Read
1. `docs/wp/WP-172.md` on the branch:
   - Stage 2 (items 7 to 12);
   - the Design notes, especially "What a wrong list does" and "Candidates against the ruling's predicate";
   - the coordinator's acceptance;
   - neon's Stage 2 handback.
2. `spec/landed/exec/WP-172.md` §4 and §8; `spec/verify.md` §2.1 and §2.3; `spec/exec.md` §2, §8.4, §8.7 and §8.8; `spec/model.md` §8.12.
3. The earlier reviews, for the classes already found in this WP: `/Volumes/AgentWork/slip-helper/.build/review-172/findings.md`, `b/findings.md` and `c/` (Stage 1 and its follow-ups).
4. WP-180's requirement on incomplete owned lists: `docs/wp/WP-180.md`. Search it for "owned".

## The unit
- PR #49, branch `wp/172-stage2-existing-enum`, head `2d0ef354`. It holds main `96c95f0b`, which is current. Neon reports a green full `cargo xtask ci` on that head. That is the gate; do not run it.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172s2`, detached at `2d0ef354`, with Kiln at the pin `040bc36bf`. It is yours alone.
- The change is `git diff 96c95f0b 2d0ef354 -- . ':!kiln'`, about 5,300 lines in 151 files.
- The item text says "section 35", while neon and the code say section 43 (`OwnedLists`). Check which is right and whether the specs agree.

## The questions
1. **A moved entity counted as existing.** Build pre and post trees where the generated list holds the key of an entity that the edit moves, or that a moved entity lands on, and `slip verify` says `Verified`. Cover:
   - W3 (`m(n)` opened by some observer): an observer outside `--only`/`--limit`; an observer whose shard is not `ok`, counted as skipped;
   - W4: a rule whose `parent` or `to_parent` is a namespace under `n` two levels down; a rule into the unnamed or an inline namespace;
   - a namespace listed whole that a moved entity arrives in through a using-declaration, a template specialisation, a friend or a redeclaration in another file;
   - `existing_local` given the wrong `file` (a `static` in a header included by two TUs; an unnamed namespace in a header);
   - a key that a rule produces (limit 1), excluded through every path: `wide`, `local`, `whole`, and an `existing` line given by hand;
   - `unlisted` of a namespace, which must climb to its nested spaces, against a nested space that a second list opens;
   - the normal form: a hand-written `existing` line under a generated whole entry, or the reverse.

   For each, run `slip parse --owned`, `slip declare` and `slip verify` end to end. Compile both images with `clang++-19 -std=c++20 -fsyntax-only` where the shape needs it.
2. **Missing data is never a shorter list.** For every input error in item 8, confirm that nothing is written: not the `DECL`, the `--existing-list` file or the `existing/` record. Also check:
   - a shard of round 0 against a later round;
   - two map runs in the store;
   - a blob shared by two observers, where one observer's shard is corrupt;
   - an incomplete list that comes only from a WP-180 missing inclusion, a skipped group, a key cycle or an abort;
   - a shard with `map.owned.unkeyed > 0` but no cause.

   Is `owned_lists_incomplete` checked on every path that publishes or reads? Can a worker's cache (`wp172_failed_publish_owned_lists_does_not_cache`) serve an old complete blob after the input changes?
3. **Staleness.**
   - Does `slip verify` refuse before any job starts, with the exact message?
   - What happens with a `DECL` written by `slip declare`, then edited by hand, so its id changes and no record matches? Is it run "as written by hand", and is that safe by the design notes' claim?
   - A record whose map run is right but whose `files` id differs.
   - A store opened by two `slip declare` runs at once.
4. **The walk is untouched.**
   - With and without `--owned`, are the digests and shard bytes identical on the fixtures and on a `lib/Support`-sized sample? Use a debug build and a few TUs; no corpus run.
   - `owned_lists::lists` drains `Walk::taints` and restores `Walk` state. Is the restore complete for every field it touches? Try a TU with a taint before, during and after the list pass.
5. **The enumeration is a function of the set of lists.**
   - Check, by reading and by a test of your own: blob order, duplicate blobs, `-j 1` against `-j 8`, a reversed compilation database, and lists that split one namespace across three blobs in different ways.
   - Is `Peak` counted as the item says?
   - Do the errors (scheme, parent closure, two keys for one id, acyclicity) fire on the union and not just per list?
6. **Item 9's 119 fixtures.** Read the 33 `differs`. Each must carry one of the item's expected reasons, with the entries listed. Any other reason is a finding, and it must not be blessed. Re-run three `same` fixtures by hand with the generated list in place of `existing.txt`, and check that the result is the same `expect.txt`.
7. **Mutants.**
   - Re-run S2-M1 to S2-M18 from neon's table.
   - Add up to 8 of your own aimed at Q1 to Q4. For example:
     - W3 checked against `--only`'s observers;
     - the normal form not dropping keys under a whole entry;
     - `unlisted` not climbing past one level;
     - the staleness check comparing the `files` id only;
     - the taint drain restoring part of the state.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
8. **Regressions.** Run, one at a time:
   - `slip_reduce --lib`;
   - `slip_digest --lib` and `--test rules`;
   - `slip_cli --test enumerate`;
   - `slip_cli --lib`;
   - `slip_model --test formats`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-172s2 && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_cli --test enumerate`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-172s2`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-172/s2/`, then delete the originals by explicit path. Scratch stores and trees go under your `SLIP_TEST_ROOT`.
- No release builds, no full gate, no corpus runs. The corpus measurement of item 11 is the coordinator's.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal tree, the commands and the result;
- must-fix, should-fix and notes, each with file:line;
- answers to Q1–Q8;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
