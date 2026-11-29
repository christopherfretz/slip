# Re-check of WP-175 fix round 7 (M4-F2: raw facts, the fold, the basis; TRUSTED BASE)

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-175 extracts per-TU facts and folds them into the namespace-migration plan (`docs/design/09-namespace-migration.md`). The plan decides which openings move whole, which split into runs, and what stays.

This is trusted base, and it is the operator's first real use case and the head of the migration's critical path. **A wrong answer is a plan that moves a stayer, wraps a stayer inside an opening it does not see, or splits code so it no longer compiles.** An over-refusal of a common LLVM or libc++ shape is a should-fix; say how common it is.

## Why this round matters
Rounds 4 to 6 each closed the shapes named, and the next re-check found the next construct of the same kind. The class is: **a construct the members extract does not model is dropped silently, or modelled for one reading only.** Round 7 was asked to fix the class by audit, not by shape:
- a table of every place in `members.rs` that skips, drops or filters a declaration, an opening or a view;
- a rule in `spec/migrate.md` §2.2: every declaration under `--from` in an owned file is a member at its own span, a member at a home span with a barrier, in `outside`, or the extract fails closed with a named cause;
- a per-TU completeness check that backs the rule.

Your main job is to judge whether the class is now closed. Do not only re-run g's shapes.

## Read
- `docs/wp/WP-175.md`, "Fix round 7 (Opus implementer, 2026-11-29)": the audit table, rulings, variants and mutation table.
- **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-175/g/findings.md` (WG1–WG4, SF/N items, R1–R6). Its probes, images and mutants are in `.build/review-175/g/`.
- The FR7 brief, `.build/impl-175-fr7/brief.md`, and its scratch and mutants in `.build/impl-175-fr7/` (`mut/`).
- 09 §5.3; `spec/migrate.md` §2.2, §4.3, §4.4, as amended.
- The render harness: `crates/slip_refactor/tests/relocate_render.rs`.

## The unit
- Head `a8fa76f88`, pushed to neon's branch `wp/175-facts-fold-basis`. It holds main `d3740ce0b` (merge `17e9173e3`).
- Review the round with `git diff 17e9173e3 a8fa76f88 -- crates spec docs`.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c`, detached at `a8fa76f88`. It is yours alone.
- The coordinator is running the full gate on it separately.

## The implementer's claims
- **The audit.** Four unsafe places, all fixed: an opening not under `--from` is now a view wherever its encloser is written (old :114, :744); a cross-file member row is recorded at its home span in Pass 3b behind a `foreign_opening` barrier (old :372); a linkage block's units are recorded at the block's span (old :370-400); an owned unit inside no owned opening is caught by the completeness check (old :492). Every other skip is "safe or now caught by the completeness check".
- **MF-G1.** Every non-namespace declaration under `--from` whose text spans inclusions is foreign, like namespaces already were. "A declaration whose two ends come through one `#include` is foreign too" (conservative).
- **MF-G2, wider than ruled.** Every owned opening not under `--from` is a view, including the root itself present in one reading only (`#ifdef O namespace legacy { #endif namespace detail {`). Views record no members, so the cost is only views the fold ignores.
- **SF-G1.** A linkage block's units are recorded at the block's span. A stayer inside pins its movers through `include_split`, so the block moves or stays whole. `linkage_block` gets no wire code.
- **SF-G2.** The extract's `check_complete` fails closed with `unit_unknown`. The fold keeps a second check with no kind exemption, using an `is_unit` bit stored as bit 1 of the old dependency byte. A byte above 3 is malformed; older blobs read as all units. Side effect: a block-scope `extern int x;` is not a unit, so its function now stays (S2) instead of failing closed.
- **SF-G3, N-G1.** R1 and R4 killed; the message is fixed.
- **Variants:** 96 + 15 (MF-G1), 31 + 3 (MF-G2), 26 + 5 + 2 (SF-G1), all correct, every image compiled by the harness; 7 by hand. g's probes give 130 OK, 8 OTHER (unkeyable `extern "C"` marks) and no WRONG.
- **Mutants:** 41; all killed except G2, G3, H2 and R2 (accepted earlier). New M1–M4 killed.
- **Its open note:** uses of a C-linkage entity from a staying unit (an unqualified `cf()`) need the rewriter (R7) to requalify them. The harness cannot name such entities, so they were not probed.

## The questions
1. **Is the class closed?** Make your own audit of `members.rs` (and any other file of the extract that decides what is recorded) from the code, without reading the implementer's table first. Then compare. Every place where something under `--from` can go unrecorded must either be safe for a stated reason, or reach a barrier, `outside` or a named failure. Report any place the implementer missed.
2. **The completeness check (SF-G2).**
   - Is it complete itself? Try declarations it might not count as units: friend declarations first declared in the namespace, a `using` declaration or directive, a namespace alias, `static_assert`, an `asm` declaration, an explicit instantiation, an explicit specialisation of a member, an enum's enumerators, an anonymous union at namespace scope, a block-scope function declaration, and a lambda in a variable's initialiser.
   - The `is_unit` byte: old blobs read as all units. Can an old blob now pass a check it should fail, or fail one it should pass? Is `FACT_BLOB_FORMAT` still right, or must it be bumped?
   - The block-scope `extern int x;` side effect: build a pair where the function staying is wrong, if you can.
3. **MF-G2, the wider view rule.** With every owned opening not under `--from` a view, check that a view never changes a plan it should not change: a view of an unrelated namespace in an owned file, and a view inside a moving run. Then probe the root present in one reading only, with S1, S2 and a policy stayer, over two TUs.
4. **SF-G1, linkage blocks.**
   - "The block moves or stays whole." When it stays whole with movers inside, is the plan correct by 09's rules, or does a mover now stay in the old root and break a dependency that uses the new root? If 09 allows it, say which rule allows it.
   - The C-linkage note: an `extern "C"` function moved to the new root, called unqualified from a staying unit. Does the plan's output compile in every reading? Is this a wrong answer now, or only a rewriter task (R7) that 09 already owns? Compile it by hand.
   - The libc++abi shapes: braced `extern "C"` blocks in `namespace __cxxabiv1` (`cxa_guard.cpp`, `cxa_exception.cpp`, `cxa_personality.cpp`). Read them in the corpus and say what the plan would do. No corpus run.
5. **MF-G1, "two ends through one `#include`" is foreign.** How common is that in LLVM and libc++, for example `.def` or `.inc` X-macro files included inside a namespace? If it pins a common root whole, that is a should-fix with numbers. Grep the corpus sources.
6. **Regressions of the earlier rounds.** Re-run g's probes and f's probes. Re-run WC1 (round 4), WF1 (round 5) and the linkage `MoverUnknown` regression (g). Each must be correct or fail closed.
7. **Mutants.**
   - Re-run M1–M4 and the four accepted survivors (G2, G3, H2, R2), and confirm or refute their acceptance.
   - Add up to 6 of your own aimed at Q1–Q4, for example: the completeness check skipping one declaration kind; `is_unit` read as true always; views limited to namespaces with a name; the linkage span replaced by the units' own spans when the block is in a header.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
8. **Regressions.** Run:
   - `slip_reduce --test fold`;
   - `slip_refactor --test relocate_fold` and `--test relocate_render`;
   - `slip_model --test migrate`;
   - `slip_cli --test pitfalls`;
   - `slip_digest --lib`.

Compile every reading's pre and post image with `clang++-19 -std=c++20 -fsyntax-only` (through the harness, plus at least six by hand).

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-175c && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_refactor --test relocate_render`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-175h`, and remove it at the end by its fully written path.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-175/h/`, then delete the originals by explicit, fully written path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths (write every path out in full).
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal tree, the policy and every reading's images;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- your audit, and where it differs from the implementer's;
- the status of each of re-check g's items;
- answers to Q1–Q8;
- the mutation table;
- Kiln findings, each with a standalone reproduction.

Also write it to `/Volumes/AgentWork/slip-helper/.build/review-175/h/findings.md`.
