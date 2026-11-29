## WP-191 review: Kiln pin 040bc36bf → fd3b10ed0 (PR #39, head 5127ad81)

### Verdict
**Do not merge as trusted base yet.** The pin move itself is sound: the schema rows, the options, the format numbers, the old-pin refusal, the API callers and the ruled verdict changes all check out. But the new Phase 2 instantiation walk in `crates/slip_kiln/src/written_ops.rs` breaks the WP's own fold rule ("a fold's inner combinations stay unmapped … any reader that needs one fails closed", `docs/wp/WP-191.md:29`). It also panics under `debug_assert` on valid C++, and silently leaves out generic-lambda instantiations. Three mutants survive.

`operator_exprs` has no production caller today (it is only re-exported, at `written.rs:89`). So none of this yields a wrong verdict now, but each would become one for the first reader. A narrow fix round is enough: fail Phase 2 closed on the shapes it does not model, and add the three tests.

### Wrong answers
**None at the verdict level.** I built 14 digest pairs, and both sides of each compile cleanly with `clang++-19 -std=c++20 -fsyntax-only`.
- Every pair whose meaning changes gave `differ`.
- Every same-meaning pair gave `equal` or a fail-safe `differ`.
- No pair gave a false `equal`.

### Must-fix
**MF1. Debug panic on valid C++** (`crates/slip_kiln/src/written_ops.rs:1411-1416`, `emit_overloaded_call`). The assert claims every walked instantiated operator has a Kiln row with the same spec and location. Kiln's §21.2 does not give that. Three shapes, each clang-valid, each panicking with "… has no matching Kiln Role::Operator row":
- (a) `namespace lib{struct A{int v;}; A operator+(A x,A){return x;}} template<class... T> auto t8(T... x){return (x + ...);} lib::A u8=t8(lib::A{},lib::A{},lib::A{});`. Kiln's SpecRef is at `+`; the inner combinations are built at `...`.
- (b) A default member initialiser in a class template: `template<class T> struct W{T a{}; bool c=(a==a);}; W<lib::A> w1;`. Kiln keys the row on the Field; the walker's `current_spec` is the class spec.
- (c) A lambda in a function template instantiation: `template<class T> bool lam(T a){return [&]{return a==a;}();} bool l1=lam(lib::A{});`. The walked `(` call has no matching row for the function spec.
- In release these end in `Unknown(no-kiln-row)`. That is fail-closed by accident, and any debug-built caller or test on LLVM-like code would crash.

**MF2. Built-in fold combinations are given as known facts with the wrong extent** (`written_ops.rs:1795-1802`, the last `else` of `emit_builtin_or_dependent`).
- Source: `enum U{u1,u2}; template<class... T> auto t8(T... x){return (x + ...);} int u9=t8(u1,u2,u1);`.
- Result: two entries `op '...' expr 'x' spec=t8 kind=Binary callee=Builtin assoc=Known(ns=[app], en=[U])`.
- `expr_range` is a pack element's extent, not the combination's.
- Kiln's only row is one `SPEC_BUILTIN` at `+`. When no Kiln row exists, the branch trusts Slip's walk, which breaks decision 2 ("never a default").
- At this pin Kiln records `REF_BUILTIN` for built-in candidates on class and enum operands, so a missing row should give `Unknown` with a named cause.

**MF3. Generic-lambda instantiations are silently missing** (`written_ops.rs:1046`, `push_lambda_children`; Phase 2 queues `specs_of` only at `:724`).
- Source: `auto g=[](auto x){return x==x;}; bool g1=g(lib::A{});`.
- Kiln has a SpecRef `==` with spec `operator()`, `how=Adl`.
- `operator_exprs` yields only the dependent pattern entry, not the instantiation. That is a fail-open gap in a list whose contract is completeness.

### Should-fix
1. **M2 survives:** no test shows an unknown flag bit making a row unplaceable, for main rows (`written_ops.rs:382`) or spec rows (`:435`).
2. **M8 survives:** nothing tests Phase 2's using-directive (`written_ops.rs:459`). My probe of a member template `tm` in `legacy::Box` shows udir = `legacy::ops`, which is correct, but no committed test pins it.
3. **M4b survives:** the role-list test in `crates/slip_digest/src/spelling.rs:657-673` lacks `Role::Label` and `Role::Redecl`, so `Label => false` at `:216` is not caught.
4. `check_walk_agrees_with_kiln` (`written_ops.rs:2313`) checks main rows only. Checking SpecRef rows too would have caught MF3.
5. `check_std_config` (`crates/slip_kiln/src/parse.rs:72`) has no caller, so "std_config's Err is an input error" holds only in its unit test. Either wire it in or drop it.

### Notes (docs)
- `spec/digest.md:498`: "WP-3686 (PR #954 …)" should be PR #948 (`60449e5d9`).
- `spec/digest.md:502`: "Kiln is parked" is stale.
- `spec/digest.md:503-504`: "friend-two-classes-rev (equal today: the limit)" is stale; it now differs.
- `decl_gen` is described as `WrittenExtents` bookkeeping in `spec/digest.md:2422`, `spec/landed/digest-kinds/WP-191.md:62` and `docs/wp/WP-191.md:225`.
  - It is actually WP-3697's counter for invalidating memoised substitution failures (Kiln `templates.rs:1714/1733/2243/2290`); `spec/digest-kinds.md:3160` has it right.
  - The `out` decision is still correct.
- `spec/digest-kinds.md:3864` gives `CallExpr.bits-member-syntax` the kind `location`, while `spec/landed/digest-kinds/WP-191.md:63` and `docs/wp/WP-191.md:226` say `flag`.
- Three same-meaning Q4 pairs come out as fail-safe `differ`: `zz191-inst-typedef-qual` (`<order>::<operands>`, since B writes `SI`), `zz191-spec-fn-qual` and `zz191-spec-var-qual`.
  - The four new rows have no reader, so this WP did not cause them.
  - I did not compare at the old pin.

### Q1–Q9
- **Q1 (schema rows):** No row is blessed without a reason.
  - The four rows are `ColdDeclData.decl_qualifier` (unsupported, `tables.rs:2172`), `TemplateTables.explicit_inst_qualifiers` (unsupported, `:4803`), `DeclArena.decl_gen` (out) and `CallExpr.bits-member-syntax` (out). They match the Kiln diff.
  - The pins moved as the landed spec states, plus the new `ColdMap<DeclId, NnsId>` pin.
  - `naming_class` on SpecRef/SubstRef is not read; the `Ast` prose notes it.
  - The only defects are the doc reasons above.
- **Q2 (options):** No option came on.
  - `fe.decl_extents = options.written` (`parse.rs:768`) is the same value the removed `-fkiln-decl-extents` word gave.
  - `consulted_bytes` stays false.
- **Q3 (verdict changes and xfails):** Every change has its ruling, and each removed xfail passes for the right reason.
  - `rules/wp158/friend-two-classes-rev` went from equal to `derived-changed fr(X, D *)::<definition>` (WP-3686), and the R26 `bad/` tree was added.
  - `subst-failed-class-partial-ambiguity-then-explicit-spec` went from indeterminate to equal (WP-3697).
  - WA1's `i-o` and `i*o` became `Unknown` (WP-3730's too-small set; fails closed).
  - The three `stay-label*` transform xfails now pass because label uses are `Role::Label` refs claimed `keep`.
  - The two `*_kiln_3722` tests are un-ignored and assert the udir positively.
  - `detailed_ref_adl_from_kiln_wp_3730` stays ignored; Kiln fixed it after the pin (`e9d3c680`).
- **Q4 (decl_qualifier and explicit_inst_qualifiers):** No fact was lost.
  - Callers: none, before or after. The only uses are `decl_scope.rs:190` (`decl_qualifier: _`), census and table rows, and a Kiln-behaviour test (`tests/written.rs:2092`).
  - So the "first only / last only" mutants do not apply.
  - The pairs and their results:

| Pair | Meaning | Slip |
|---|---|---|
| member instantiated twice, both orders | same | equal |
| instantiated twice, other entity | different | differ |
| instantiated twice, qualifier swapped | different | differ |
| through a typedef qualifier | same | fail-safe differ |
| typedef to another entity | different | differ |
| qualified explicit spec of a function template | same | fail-safe differ |
| function spec through an alias, other entity | different | differ |
| qualified explicit spec of a variable template | same | fail-safe differ |
| variable spec through an alias, other entity | different | differ |
| friend function, other qualifier | different | differ |
| friend template-id via `using m::X` | same | equal |
| friend template-id via namespace alias | same | equal |
| friend template-id, other namespace | different | differ |
| non-template friend via alias | same | equal |

- **Q5 (unmapped entries):** Mostly yes; the folds do not.
  - `REF_BUILTIN` (flags 64) on a class operand with a conversion (`c + 1`), an enum operand and a macro operand (`ADD(c, 2)`) all give `Builtin` with no entity, and are excluded from the refs and the dependent names.
  - Label 17 maps to a local scope, Block or Lambda (`tests/written.rs:2043`). `refs.rs:90` refuses it; the WP-149 role table and the UnsupportedRole test pass.
  - The std_config Err test passes (but see should-fix 5).
  - The KM1 disagreement gives `Unknown`. There is no debug gate on that path, and forcing it is mutant M1.
  - **The §21.2 folds do not fail closed** (MF1, MF2).
  - The WP-3724 reader fails closed (`tests/written.rs:2171`).
- **Q6 (formats):** Consistent.
  - PCH 193 and image 106 match Kiln (`pch_snapshot.rs:181`, `bmi_image.rs:106`; at the old pin they were 188 and 102).
  - No stale numbers remain in `README.md`, `spec/cdb.md`, `spec/digest.md` or `spec/harness.md:1387`.
  - Old image refused: `slip_kiln parse::tests::wp173_old_module_image_version_is_refused` passes.
  - Old store refused: `slip_cli --test verify wp173_old_kiln_pin_plan_and_map_run_are_refused` passes.
  - No Slip test covers a PCH from the old pin; Kiln owns that check.
- **Q7 (operators):** WP-176's suite (`written_operators`) gives 49 passed and 2 ignored: the WP-3730 test and the cost measure.
  - udir is known for an inline member, an out-of-line member, a nested class, a lambda and a member template, so 09 §20's post-pin expectation holds, and `wp191_operator_udir_unknown_refused_09_s20` asserts it.
  - All of these match clang:
    - ADL to `lib::operator==` from another namespace;
    - a hidden-friend `operator<`;
    - the member `M::operator+(M)` against the non-member `operator+(M, int)`;
    - built-ins on scoped and unscoped enums;
    - the rewritten `!=`, a constructor initialiser, a default argument, an explicit instantiation, a local class, a member template, a static data member and a variable template.
- **Q8:** see the table below.
- **Q9 (regressions):** All green.

| Suite | Result |
|---|---|
| `slip_kiln` (all tests) | pass |
| `slip_digest --lib` | 363 passed, 4 ignored |
| `slip_digest --test equal` | 7 passed |
| `slip_digest --test differ` | 7 passed |
| `slip_digest --test tables` | 30 passed |
| `slip_cli --test rename` | 48 passed |
| `slip_refactor --lib rename` | 8 passed |
| `cargo xtask transform` | 111 passed, 0 failed, 1 skipped, 200 xfail; no xfail added |

The flaky `counterfactual_oracle_toggles_beyond_16` failed once, during the M4b mutant run. The clean run passed it.

### Mutation table
| # | Mutant | Result | Killed by |
|---|---|---|---|
| M1 | `cross_check_assoc` always trusts Kiln (`written_ops.rs:281`) | killed | `wp191_forced_km1_disagreement_fails_closed`, `adversarial_both_orders_operands_rewritten_and_bases`, `assoc_set_enclosing_and_outer_order_independent_wa1` |
| M2 | `KNOWN_REF_FLAGS` and `KNOWN_SPEC_FLAGS` checks removed (`:382`, `:435`) | **survived** | — |
| M3 | `REF_BUILTIN` given a default entity, the previous row's (`written.rs:526`) | killed | `wp191_ref_builtin_enum_no_entity`, `builtin_selection_*` (2), `adversarial_macro_*`, `adversarial_include_*`, `walk_agrees_with_kiln_row`, `check_walk_agrees_linear_smoke` |
| M4a | `Label` added to `left_out` (`written.rs:101`) | killed | only by the assertion `!left_out(Role::Label)` at `written.rs:1341` |
| M4b | `spelling.rs:216` `Label => false` | **survived** | — |
| M5 | map-run `tool_kiln` check off (`verify_cmd.rs:59`) | killed | `wp173_old_kiln_pin_plan_and_map_run_are_refused` |
| M6 | `check_kiln_version` off (`commands.rs:419`) | killed | the same test |
| M7 | `flags_disagree` ignored (`written_ops.rs:1451`) | killed | `wp191_unplaceable_and_flag_disagreement_fail_closed` |
| M8 | Phase 2 using-directive dropped (`written_ops.rs:459`) | **survived** | — |

The removed REF_BUILTIN skip in `refs_of` would be an equivalent mutant (the entity is already `None`), and so would the `DeclKind::Label` arm in `scope_of_decl`. Every mutant was reverted with `git checkout -- <file>`.

### Kiln findings
**None new.** The fold rows (one row at `+` for N−1 combinations built at `...`) are documented §21.2 behaviour, already tracked as WP-3715, so Slip has to fail closed there. The one-element fold's `SPEC_BUILTIN` row is documented in §18.13.6. WP-3730 is already fixed after the pin (`e9d3c680`).

### Hygiene
The probes are saved in `/Volumes/AgentWork/slip-helper/.build/review-191/`:
- `probes/zz_191.rs`
- the 14 `probes/equal/zz191-*` fixtures
- the clang files in `zz/`
- the logs `m*.log`, `q9-*.log` and `zz*.log`

The originals were deleted by explicit path, and `/build/slip-helper/zz-191` was removed. `git status --short` in the worktree is empty, and HEAD is still 5127ad81.