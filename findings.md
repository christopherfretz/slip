# WP-172 stage 1 follow-ups (`9ccf105f`): independent re-check

## Verdict
**Merge.** I found no wrong answer. Every shape I probed is either equal when it should be, or a finding (fail closed). The S2 KEY_CYCLE is gone as a class. All the Q5 regressions pass.

There is one should-fix. It is an over-refusal that already exists on main and comes from WP-144, not this unit, but it will block Stage 2 on LLVM, so it needs its own package.

## Wrong answers
None.

## Must-fix
None in this unit.

## Should-fix (separate package; also on main `9fc7a123`)
**An out-of-line definition written inside a namespace opening fails whenever the target namespace has an existing entity in that observer.**
- **What it covers:** member functions, static data members, member classes and member templates, of both templates and non-templates.
- **Why it happens:** the `lexical_ctx` row (`decl_scope.rs` `lexical()`, `write_ref_opt(written_scope)`) writes the namespace in its own view. `acme` stays `acme`, while the pre image says `legacy`. So the declared unit differs.
- **Minimal reproduction (q3m).** Both files are accepted by `clang++-19 -std=c++20 -fsyntax-only`.
  - `a.cpp`:
    ```cpp
    namespace acme { int x() { return 0; } }
    namespace legacy { struct C { int f(); }; int C::f() { return 1; } }
    ```
  - `b.cpp` is the same with `acme` in place of `legacy`.
  - `existing.txt` is `acme::x()`; `rules.txt` is `relocate legacy => :: acme`.
  - **Result:** `legacy::C::f()`'s declared unit differs, so the case is not equal.
- **Controls:**
  - With no `existing` list it passes (q3e).
  - With the definition qualified at global scope it passes (q3n).
  - Any existing entity under `acme` triggers it, even one in a nested namespace (q3o).
- **Impact:** in `.corpus/llvm`, about 660 `llvm/lib` .cpp files open `namespace llvm {` and define members inside it, plus the header templates. No shipped fixture covers this: `out-of-line-member-in-existing-file` defines at global scope.

## Notes
1. **Block-scope externs over-refuse.** An all-instantiated block-scope `extern` inside a member function of an existing template climbs to a function context, returns None, and so is not existing (q1l, q1l2). This fails closed and is rare in LLVM.
2. **G2 is arguably a correct finding, not only an over-refusal.** In the pre image the two friends are two entities (`acme::f` and `legacy::f`); in the post image they are one, and any ADL call in the pre image is ambiguous. This holds for every friend declared by both an existing and a moved template, so an existing-ness mistake there cannot produce `equal`. R2 shows this: it changes the output, and the result is still a finding.
3. **Wording.** The WP doc says the climb goes through "lexical contexts". The code climbs the semantic `ctx()` after the first step. The code is right; the doc wording should change.
4. **G4's point-of-instantiation half** needs no mutant: the code never reads the point of instantiation, so it is excluded by construction.
5. **G1a** is a finding with or without S1, so no mutant can kill only it. That is expected.

## Q1: wrong answers in S1
None found. 26 probes, all compiled with clang++-19 on both sides.
- **These shapes are equal as they should be, at head:**
  - moved-type arguments (q1a);
  - partial specialisations (q1c, q1c2, q1c3);
  - a member template of an existing class, including `Outer<Tag>::In<Tag>` (q1d);
  - a nested class instantiated in moved code (q1e);
  - a friend function template (q1f);
  - an explicit instantiation in moved code (q1g);
  - an alias template (q1h);
  - inline namespaces (q1i, q1i3);
  - a dependency template under the new root (q1j) and under the old root (q1k);
  - a member template of an explicit specialisation (q1m);
  - a member template of a moved class (q1n);
  - two existing templates (q1o);
  - a block extern in a moved template (q1l3).
- **These are findings, correctly or failing closed:**
  - a friend in both an existing and a moved template, in both orders (q1b, r2);
  - an inline namespace listed on one side (q1i2);
  - one of two templates unlisted (q1o2);
  - a moved argument template that also befriends (q1p).
- **Why it holds:** a hidden friend's pre-image namespace is its instantiating class's namespace. So existing(friend) is exactly existing(template), as long as existing(template) is right.
- **The climb cannot stop at the wrong template:**
  - A local class cannot define a friend function.
  - A friend declaration in a local class, or in a lambda's closure, needs a block extern whose context is a function. That gives None, which fails closed.
  - It only passes CXXRecord, ClassTemplateSpecialization and ClassTemplate.
- **It cannot run without end:** it is bounded by CTX_LIMIT (4096).

## Q2: S2
The cycle is gone as a class.
- **Two new probes** go through both `rule_applies` sites:
  - q2a is a namespace-scope redeclaration whose signature has `decltype(gf(Tm<int>{}), U{})`;
  - q2b is the out-of-line variant.
  - Both verify at head. Both fail on main and under S2-undo.
- **The comment's argument at `key_in`'s `rule_applies(e, None)` holds:**
  - the `mapped_name(p)` calls with p ≠ e are filtered;
  - `namespace_parent` with view None uses `entity_view(member)`;
  - any other re-entry would be a real cycle, which ends in KEY_CYCLE and fails closed.

## Q3: G2 and the older out-of-line bug
Both only refuse. Neither ever gives a wrong `verified` or `equal`.
- **G2** fails closed for the structural reason in note 2.
  - In LLVM I found no friend whose parameters name two different class templates, so about 0 hits.
- **The older bug** (a pattern friend in an out-of-line member class keyed as a namespace candidate) fails closed.
  - In llvm and clang there are 2 out-of-line member classes of class templates (IntervalMap's `const_iterator` and `iterator`). They have only `friend class`, so 0 hits.
  - In libcxx there are 70 out-of-line member classes, with 26 non-class friends across about 10 `__ranges` headers (`filter_view`, `zip_view` and others). These will hit once libc++ is in scope.
  - Note that the should-fix above masks this bug whenever the out-of-line definition is written inside a namespace opening.

## Q4: mutation table
- **Method:** each mutant ran `--test rules`, `--test owned_lists` and `--lib owned_lists`, and was reverted with `git checkout -- crates/slip_digest/src`. After all of them, `git diff` on src was clean.
- **Columns:** "Shipped" is the number of shipped fixture dirs that newly fail; "My probes" is the number of my probes whose result changed.
- **Baseline:** no test failures except my q1l4 probe, which has a broken name. I ignored it.

| Mutant | Shipped | My probes | Result |
|---|---|---|---|
| Q2 (S1 branch removed) | 13 + 2 lib tests | – | killed |
| Q8 | 4 | moved probes | killed |
| S1-undo | 14 | – | killed |
| Q4 | 0 | 0 | survives (equivalent, as the implementer said) |
| S2-undo | 11 | q2a, q2b | killed |
| no-climb | 1 | 6 | killed |
| climb-no-spec-check | 0 | 0 | survives; equivalent, see below |
| G1-list-given | 5 | 11 | killed |
| G2-any | 1 | 2 | killed |
| G3-any-instantiated | 10 | 2 | killed |
| G4-args | 1 | 5 | killed |
| G5-explicit-spec | 1 | 0 | killed |
| G3-skip-source-decls | 2 | 0 | killed |
| R1: a None climb is skipped (fail open) | 0 | 2 (q1l3, q1l2) | killed only by my probes |
| R2: first declaration only | 0 | 1 (r2_moved_first) | killed only by my probe; still a finding |
| R3: defining declarations only | 0 | 0 | survives; harmless, see below |
| R4: a function context climbs on | 0 | 1 (q1l2) | killed only by my probe |
| R5: lexical climb instead of semantic | 0 | 0 | survives; likely equivalent, see below |
| R6: stop at the innermost template | 1 | 3 | killed |

Why the three survivors are harmless:
- **climb-no-spec-check:** an all-instantiated entity's climb always passes a specialisation, so the check never decides anything.
- **R3:** chain-order and defining-subset mutants can only differ when a friend is declared by two templates. If both are existing or both moved, the answer is the same. If they are mixed, the pre image has two entities, which is always a finding (note 2).
- **R5:** lexical and semantic contexts differ only for out-of-line definitions. An instantiated member class's lexical context is its specialisation.

**Test gaps:** R1, R2 and R4 are killed only by my probes, so the shipped suite would not catch them. R1 is a fail-open mutant. I suggest shipping three fixtures, copied from the probes:
- `zz_c_q1l3_block_extern_moved_template` (kills R1);
- `zz_c_q1l2_block_extern_only` (kills R1 and R4);
- `zz_c_r2_moved_first` (kills R2).

## Q5: regressions
All pass.

| Command | Result |
|---|---|
| `slip_digest --lib` | 361 passed, 1 failed, 4 ignored on the first run |
| `slip_digest --test rules` | 22 passed |
| `slip_digest --test owned_lists` | 10 passed |
| `slip_digest --test differ` | 7 passed |
| `slip_digest --test equal` | 7 passed |
| `slip_cli --test owned_lists` | 3 passed |
| `slip_verify` | 200 passed across 11 binaries |

The one `--lib` failure was the known flaky `records::tests::counterfactual_oracle_toggles_beyond_16` (walk/depth). It passed when rerun alone.

## Kiln findings
None.

## Housekeeping
- The worktree is at `9ccf105f`, and `git status --short` is empty.
- `/build/slip-helper/zz-172c` has been removed.
- Probes (41 dirs) are in `/Volumes/AgentWork/slip-helper/.build/review-172/c/probes/`.
- Mutation scripts and logs are in `/Volumes/AgentWork/slip-helper/.build/review-172/c/mut/`.
- Regression logs are in `/Volumes/AgentWork/slip-helper/.build/review-172/c/logs/`.