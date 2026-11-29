# Re-check of WP-186 fix round 3 (API-D4a typed claims checker; TRUSTED BASE)

(model: opus; 2026-11-29)

You are re-checking fix round 3 of WP-186 for Slip, a semantically aware C++ refactoring and verification tool in safe Rust on the Kiln front end.

WP-186 is the typed claims checker: `slip_digest::claims`, `slip_verify::claims`, and DECL v5 section 3 `assumptions`. It proves that an edit preserves behaviour because a condition is decided or an operand is neutral. It folds through Kiln's `Oven::try_fold` and through a structural evaluator (`eval.rs`).

This is trusted base:
- **A false `Proved` is a wrong answer.**
- No plan field may be believed without recomputing it.
- An over-refusal is a should-fix only when it hits a shape real claims use. Say how common it is.

Fix round 1 was neon's. Rounds 2 and 3 were done by an Opus implementer here.

## Read
- **The re-check this round answers:** `/Volumes/AgentWork/slip-helper/.build/review-186/c/findings.md`:
  - WA1: `sizeof`/`alignof` folded to 0 or 1;
  - WA2: the kept operand's type is not checked;
  - SF-1, SF-2 and N-b.
  - Its probes are in `.build/review-186/c/`.
- The earlier reviews, for the classes: `.build/review-186/findings.md` and `b/findings.md`.
- `docs/wp/WP-186.md`: "Fix round 3", with its variant tables and the mutation table.
- `spec/verify.md` §11.4 and §11.5, as amended.
- The implementer's scratch is in `.build/impl-186-fr3/`:
  - `cpp/`, the clang programs;
  - `mut/muts5.py`, `run5.py` and `run5.log`;
  - the probes `zz_fr3_variants.rs` and `zz_fr3_lookup.rs`.

## The unit
- Head `0e324205`, on neon's branch `wp/186-typed-claims-checker` (PR #35). The round's commits are `d58eaafe` and `0e324205`; `feb30ef3` merges an older main.
- Review the round with `git diff 02a2f4b0 0e324205 -- crates spec docs`, minus main's changes.
- Your worktree is `/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186d`, detached at `0e324205`. It is yours alone.
- The coordinator gates it separately, with current main merged.

## The implementer's claims
- **WA1:** a positive layout list in `crates/slip_digest/src/claims/layout.rs`. It is checked in `can_safely_try_fold`, in the mode scan of callee bodies, and in the structural evaluator. Anything off the list is `NotEvaluable` with a named cause.
  - The list is stricter than the ruling in four ways: `alignof` of a named variable or member; typedefs and enums with layout attributes; `__alignof` needing preferred alignment to equal ABI alignment; and records under `__builtin_bit_cast` and the traits.
  - Its argument: `offsetof` is safe on any record, because Sema always computes that record's layout.
- **WA2:** `NotProved(KeptTypeDiffers)`, §11.5. The kept operand must match the parent's type, value category and bit-field-ness. The only conversion absorbed is lvalue-to-rvalue, for scalars of one unqualified type, at a fixed list of places that take a prvalue.
  - **Two more false `Proved` results it found and fixed:**
    - a kept id-expression under `return`, `co_return` or `throw` (implicit move);
    - Kiln's implicit constructor node hiding a class prvalue branch or a user-defined conversion.
- **SF-1:** a test was added, but mutant X5 survives. The implementer argues that X5 is equivalent under today's Kiln, for three reasons:
  - the lookup table already holds the inline namespace's overload;
  - unnamed-namespace functions keep the spelled name;
  - `redecl_context` attributes the using-declaration.
- **SF-2:** new messages (K-new2 orphan, and "a type such as `decltype`").
- **N-b:** `enum : bool` accepts `Bool(true)` and `Signed(1)`.
- Mutants: 47, with three survivors: O3, X5 and X6, each argued equivalent.
- Its caveats:
  - the run-time column is AArch64 only;
  - the mode-scan layout check cannot be reached today;
  - WA2's list of prvalue places refuses some correct cases (under `sizeof`, as call arguments, bound to references).

## The questions
1. **Are WA1 and WA2 closed as classes?**
   - Re-run re-check c's probes. Then go past them.
   - **WA1:** look for any path to a layout value that the list does not see:
     - `sizeof...` (a pack size, not a layout, which must not be refused);
     - `sizeof` in a template argument of a callee's return type;
     - `alignas` on a member;
     - `__builtin_offsetof` with an array index or a nested member;
     - `__is_layout_compatible`, `__has_unique_object_representations`, `__is_trivially_copyable` and other traits that read layout or bit-fields;
     - a `constexpr` variable initialised from `sizeof` in another TU's header and read in the claim;
     - `std::bit_cast` through libc++, and `__builtin_bit_cast` of a type that holds an uncached record;
     - pointer arithmetic or `std::size` on an array of an uncached record;
     - a `_BitInt` member inside an otherwise cached record;
     - `sizeof` of a lambda's closure type.
   - Test the claim that `offsetof` is always safe: an `offsetof` on a template specialisation's member, or one inside a dependent context.
   - **WA2:** look for any other place where the kept operand and its parent can differ in a way that changes behaviour:
     - integral promotion of a `char`, `short` or `bool` operand kept from `?:`;
     - `const` or `volatile` on one branch;
     - a reference-to-array or function-to-pointer decay;
     - an overloaded call whose overload set the kept operand changes (`f(K ? a : b)` with `f(int)`/`f(long)`);
     - `auto x = K ? a : b;` against `auto&`;
     - `decltype(auto)` returns;
     - a structured binding;
     - a `co_await`/`co_yield` operand;
     - a ternary as the operand of `&`, `++` or `sizeof`;
     - a ternary in a template argument;
     - a kept operand that is a bit-field read through a reference.
   - For the implicit-move class, cover a parenthesised `return (a);`, a lambda, a parameter, and a structured binding.
   - Compile each with `clang++-19 -std=c++20` and print the result. Use `static_assert` for x86_64 layout values (`--target=x86_64-linux-gnu -fsyntax-only`).
2. **X5.** Read the mutant and the three arguments. Try to kill it:
   - an inline namespace inside an unnamed namespace;
   - a using-directive in place of the using-declaration;
   - a friend declared in a class in an unnamed namespace;
   - an overload added after the use;
   - a function template.

   If it is equivalent, say why in one paragraph that a later reader can check. Do the same for O3 and X6 if anything this round has changed them.
3. **The over-refusals.** How often do real claims meet WA2's refused prvalue places (call arguments, reference binding, `sizeof`)? Read the claims WP-186's fixtures and 09's migration would make, and any existing `assumptions` sections in the fixtures. If a refusal hits a common shape, say which, and propose the narrowest rule that would admit it.
4. **SF-2 and N-b.** Are the messages accurate for every case that reaches them? Does N-b's `Signed(1)` admit `Signed(2)`, or a value of a wider underlying type?
5. **Mutants.**
   - Re-run the implementer's 47 (`run5.py`).
   - Add up to 6 of your own aimed at Q1. For example:
     - the layout list admitting typedefs without unwrapping;
     - the implicit-constructor look-through going one level too deep;
     - the `return` refusal skipping parentheses;
     - the bit-field check reading the parent only.

   Each must be killed by a non-`zz` test, or it is a finding. Revert each with `git checkout -- <file>`.
6. **Regressions.**
   - `slip_digest`: `--lib`, `--test claims`, `--test fold_differential`. The pins must still be `kiln_only=4`, `checker_only=79`, `disagreements=0`.
   - `slip_model`: `--test claims`, `--test declared`, `--test formats`.
   - `slip_verify`: `--test claims`.

## Method and host rules
- Narrow tests only, for example `cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-186d && source /Volumes/AgentWork/slip-helper/scripts/env.sh && cargo test -p slip_digest --test claims`.
- Use a private `SLIP_TEST_ROOT=/build/slip-helper/zz-186d`, and remove it at the end.
- Run one cargo command at a time. Long commands run in the background; wait for them with a foreground `timeout` loop on a log line. **Never end your turn while a command you need is still running**: you will not be woken.
- The flaky `records::tests::counterfactual_oracle_*` (`walk/depth`, WP-208) may fail once in `--lib`. Rerun it alone and say so, and do not count it as a kill.
- Probes are untracked and prefixed `zz_`. Copy them to `/Volumes/AgentWork/slip-helper/.build/review-186/d/`, then delete the originals by explicit path.
- No release builds, no full gate, no corpus runs.
- Never `pkill` or `killall` by pattern. No `rm` of globs or variable-rooted paths.
- No `git stash`, no commits, no push, no hard links. Never run a test binary bare.
- At the end, `git status --short` must be empty, apart from `kiln`.

## Final message
Your final message is your findings document, as text:
- the verdict: merge as trusted base, or not;
- wrong answers, each with a minimal claim, clang's result and Slip's;
- must-fix, should-fix and notes, each with file:line;
- the status of each of re-check c's items;
- answers to Q1–Q6;
- the mutation table;
- Kiln findings, each with a standalone reproduction.
