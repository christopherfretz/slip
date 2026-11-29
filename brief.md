# Re-check of WP-106 fix round 3 (type rows needing templates and expressions; TRUSTED BASE)

(model: opus; 2026-11-29)

You are an independent reviewer for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

`slip_digest` is the trusted base. The worst defect here is a wrong `equal` between two different types, because the type digest is in every signature, every overload key and every reference. **A wrong `equal` is a wrong answer.** An over-refusal is a should-fix; say how common the shape is in real code (libc++, LLVM).

Fix round 3 was done by an Opus implementer here. Treat its claims as claims.

## Read
1. **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-106/c/findings.md`. It covers G (the gate failure), the wrong answers r01/r04/r28/r30/r31 (MF1) and r29/r33 (MF2), SF-A, SF-B and SF-C, notes, and its mutation table.
   - Its probes are in `.build/review-106/c/`: `probes/`, `probes_eq/`, `cpp/`, `mut/` and `tools/`.
   - The earlier reviews are `.build/review-106/findings.md` and `.build/review-106b/findings.md`.
2. **The rulings:** `/Volumes/AgentWork/slip-helper/.build/impl-106-fr3/brief.md`.
3. `docs/wp/WP-106.md`, "### Fix round 3 (Opus implementer, 2026-11-29)", and `spec/landed/digest/WP-106.md`, "Fix round 3". Also the spec section that holds the lost-sugar rule and the new cause `SpecInfo/args-unkept`.
4. The implementer's scratch is in `.build/impl-106-fr3/`: `tools/mutate.py`, `tools/fr3_mut.py`, `logs/probes_final.summ` and `mut/run1.out`–`run3.out`. Its probes are there too.

## The implementer's claims
- **G:** both equal fixtures use literal operands. The original pairs moved to `differ/_/typeof-operand-expr-{names-entity,two-entities}`.
- **MF1:** `templ_link` scans `args_as_written`, pinned by `differ/_/typeof-unqual-k1-spec-head-cause`.
- **MF2, wider than ruled.** The cause `SpecInfo/args-unkept` is keyed on the enclosing specialisation's canonical arguments. It also refuses:
  - every specialisation in a TU whose type arena holds both an unproven `__typeof_unqual__` and an `_Atomic` or address-space type. The reason: the sugar can hide in a value, as in `X<__is_same(UQ,int)>`, which is canonically `X<false>`;
  - implicit instantiations over a K1 type;
  - friends.

  The stated cost: plain `_Atomic` and address-space specialisations are never `equal`. In such a TU every specialisation is refused, the standard library's included. Nine `indeterminate/_` expectations gained lines.
- **SF-A:** the scan is memoised per node (keyed by kind and id), order-independent, and dedupes `Nns`, `TName` and `Args`. `typedef-alignment-bound` went from 11.9 s to 2.3 s. `the_scan_of_a_typedef_chain_is_linear` was added.
- **SF-B:** the scan has its own height bound, `1 << 15`; past it, or on a cycle, it fails closed with `walk/depth`. The 6k probe is equal again.
- **SF-C:** the reviewer's five probes ship as `indeterminate/_/typeof-unqual-k1-*`.
- **Variants:** 190 directories, each either flagging side B or differing correctly. It also fixed:
  - a canonical fast path that skipped argument lists holding a written expression (w16);
  - nested class arguments that were not checked (w04).
- **Mutants:**
  - X13 now survives alone, because neon's sweep scans reach the same sugar; with SW-M3 and SW-M4 also applied, it is killed.
  - X03 is equivalent.
  - A list of unpinned survivors is the same as round 2's.

## The unit
- Head `da0acf3f` on neon's branch `wp/106-digest-type-rows`, holding main `afe395aa`. The coordinator gates it with main `96c95f0b` merged.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b`, detached at `da0acf3f`. It is yours alone.
- The round: `git log --first-parent 388a295c..da0acf3f`, and the diff from `cbcf9242` (FR3's main merge) to `da0acf3f`.

## The questions
1. **MF1 and MF2 closed as a class?** The class is sugar that Kiln loses (K1) at a position the scan never reaches or that Kiln does not keep.
   - Re-run every probe of re-check c, and the implementer's 190 directories.
   - Then go further:
     - sugar hidden in a value through other traits: `__is_same`, `sizeof`, `alignof`, `__builtin_types_compatible_p`, `std::is_same_v` and `noexcept(…)` of an expression over the type;
     - a specialisation over a type that is `_Atomic` only through a typedef chain or `decltype`;
     - `__typeof_unqual__` in a function type's parameter;
     - a lambda's parameter type (note the lambda-arm ruling);
     - an alias template that drops its argument;
     - a variable template specialisation;
     - a concept-id's arguments;
     - a deduction guide.
   - Compile both sides with `clang++-19 -std=c++20` and prove the types differ (`static_assert(!__is_same(…))`, or a run).
2. **MF2's breadth: is it right, and what does it cost?**
   - How common are `_Atomic` and address-space types in libc++, LLVM and Linux-style C++ headers? Does `<atomic>` in libc++ use `_Atomic`? Grep `.corpus/llvm/src/libcxx/include` and `.corpus/llvm/src/llvm/include`.
   - If libc++'s `<atomic>` is `_Atomic`-based under clang, does every TU that includes `<atomic>` and also has a `__typeof_unqual__` get every specialisation refused? Find out whether libc++ uses `__typeof_unqual__` anywhere.
   - Estimate how many TUs of an LLVM build this refuses, from greps; no corpus run.
   - Is the refusal TU-wide only when *both* kinds are present, as claimed? Build a TU with only `_Atomic` and one with only `__typeof_unqual__`.
   - Recommend whether the breadth should stand until Kiln K1 (WP-3735) is at the pin, which the spec says removes it.
3. **SF-A and SF-B.**
   - Is the memo really order-independent? Build two TUs that differ only in declaration order, and compare every unit's digest and cause.
   - Is the `1 << 15` bound reachable on real code? Is the result under the bound identical to the unbounded scan?
   - Give the timings of `typedef-alignment-bound`, `zz_stress_decltype_call` and the 6k probe at the head and at main, in a debug build.
4. **G and the changed expectations.** Read each of the nine `indeterminate/_` expectations that gained lines, and the two moved pairs. Is each a correct refusal, or a test bent to pass?
5. **Mutants.**
   - Re-run re-check c's table and FR3's mutants.
   - Check X13: is it really killed only together with SW-M3 and SW-M4, and does any shape exist where X13 alone gives a wrong `equal`?
   - Is X03 equivalent?
   - Add up to 8 of your own aimed at Q1–Q3, for example:
     - the TU-wide gate requiring only one of the two kinds;
     - `args_as_written` scanned but the result dropped for partial specialisations;
     - the memo keyed by id without kind;
     - the bound off by one;
     - the w16 fast path restored for one argument kind.
   - Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
6. **Regressions.**
   - `slip_digest --lib`, `--test differ`, `--test equal`, `--test indeterminate`, `--test tables`, `--test owned_lists`;
   - `slip_cli --test pitfalls`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-106b && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test differ`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-106d`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` may fail once in `--lib`. Rerun it alone and say so.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-106/d/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a pair and clang's proof that the types differ;
- must-fix, should-fix and notes, each with file:line and a proposed fix;
- the status of each of re-check c's items;
- answers to Q1–Q6, including your recommendation on MF2's breadth;
- the mutation table;
- Kiln findings, each with a standalone reproduction.

Also write it to `/Volumes/AgentWork/slip-helper/.build/review-106/d/findings.md`.
