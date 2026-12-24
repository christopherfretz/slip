# Front end 528f401ce9 under Slip: what the pin move has to decide

Measured 2026-12-24 with a trial build: Slip at the head of WP-772 (818648e3c4, scheme 17), front end
528f401ce9f8b4fcfe2654d56bec923b66db4582 instead of 69eb598d4f, debug build. Trial edits: `pin-528-trial-edits.diff`
beside this file (it also holds two printing edits in `verify_wrong_images/wp611.rs`; leave those out).

## Tests that change their end (`slip_cli`, `verify_wrong_images`, module `wp611`)

| Test | Program | Old end (69eb598d4f) | New end |
|---|---|---|---|
| `wp611_known_loss_a_range_that_a_reflection_function_iterates` | `meta-iterated`, right image | `not_verified`, only cause `unaccounted digest/body-unheld` | `verified` |
| `wp611_known_loss_an_expansion_statement_with_a_variable_in_no_statement` | `expansion-local`, right image | the same | `verified` |
| the same test | `expansion-range`, right image | the same | `verified` |

Wrong twin of each (the use returns 50 for 7), on the new front end: all three stay `not_verified`, without a cause:
- `meta-iterated`: `changed` on `R::begin() const`, `R::end() const`, `first`; `derived_changed` on `first::<value>`.
- `expansion-local`: `changed` on `fixed()`, `global()`, `local()`, `tuple()` and the template `h`; `derived_changed` on
  `h<int, int>(int, int)::<definition>`.
- `expansion-range`: `changed` on `A::end() const` and `range()`.

The tests hold only the wrong twin of the first one. When they are turned round, add the other two.

## Fields that the trial leaves out of the digest: the pin package must decide them

All three are `_` in the trial build. So "verified" above is not yet proof that nothing is missed.

1. `kiln_ast::stmt::ExpansionData.count` (a list of expressions): what `end`, `-`, `++`, `!=` and `+` selected while the
   front end counted the elements of an iterating expansion statement.
2. `kiln_ast::stmt::ExpansionData.count_form` (`ExpansionCount`: `None`, `Difference`, `Compared`, `ComparedIter`): which
   entries the list has.
   Both are written, or named as left out, in three places that have to agree: `crates/slip_digest/src/stmt.rs` `expansion`,
   `crates/slip_digest/src/tree/build.rs` (the `CXXExpansionStmt` arm, `let &ExpansionData`), and the table
   `kiln_ast::stmt::ExpansionData` in `spec/digest-kinds.md` (then bless `src/tables.rs`).
3. `kiln_ast::decl::ColdDeclData.eval_loops` (function -> five expressions for each range-based `for` of a library body that
   the front end builds for its own evaluation; read by `Ast::eval_loops`). Place: `crates/slip_digest/src/decl_scope.rs`
   `cold_rows`, and the table `kiln_ast::decl::ColdDeclData` in `spec/digest-kinds.md`.

The front end's comments say that nothing evaluates or emits these expressions again and that no other place names what
they selected. So a move that makes such a loop select another `begin`, `end` or operator, with equal bodies around it,
could be visible only there. I have not tested that. Two programs decide it: an expansion statement, and a reflection
function that iterates a range, whose `end` is found by argument-dependent lookup and is another function after the move
with the same count.

## Other edits that the build needs

- `crates/slip_kiln/src/snippet.rs` `io_change`: new fields of `Args`, `launcher` and `dump_key_entities`. `_` in the trial; decide
  whether each belongs to the list of fields that change input or output.
- `crates/slip_kiln/src/toolchain.rs`: `Toolchain::gcc_from_driver` is gone. `gcc_origin == GccOrigin::BuildDefault` has its old
  meaning (the installation that the built-in default GCC reported); `GccOrigin::Program` is a new way to an installation.
- `crates/slip_digest/src/tables.rs`: five schema pins differ: `ColdDeclData`, `DeclArena`, `ExpansionData`, `StmtArena`, `Ast`. The
  trial switches the check off; the pin package must set the new values after it has read the fields.

## Unchanged ends

- `migrate_run`, `wp609` (with this package's tests): all pass, 0 changed ends. `verify`, the older store: 3 of 3.
  `verify_wrong_images`, `reflections` and `wp611`: 25 of 27, the two above.
- The three limits of WP-772 stay: no reference row for the name after a qualifier in `^^` (`unclassified row (RQ-2): role nns`);
  `^^object<int>` of a moved variable template; `^^U::na`, `^^Al<U>` and a block-scope alias undecided by name. `^^U::na` has the
  cause `kiln/spec-row-miss` besides.
- `slip_digest`: 1931 passed, 23 failed, 6 ignored; every pair of a reflection keeps its end. The 23 are in the next section.

## `slip_digest`: 23 tests that fail there

The count is by test function; `differ` is one test with 4 failing pairs.
A test ends at its first failing assertion, so what stands behind that assertion did not run. No test failed because a
wrong pair was accepted, and more than that this run does not show.

### 1. Turned for the better

- `_/expansion-prelude-adl` (an iterating expansion statement, `begin` found by argument-dependent lookup): `digest.bodies.unheld`
  is 0 on both sides, the fixture expects 1. A wrong pair by design. It fails in `differ` and in `determinism`
  `keys_and_names_are_unique`.
- The two `wp611_known_loss_*` tests of `slip_cli` (table at the top): the right images are verified, the wrong twins refused.

### 2. Lost certificates

One cause, `unaccounted substitution/unaccounted`, and the front end means it (its spec/ast.md 18.14.15, WP-5745): text that a
substitution did not reach now counts in the key's account. "Skipped text" below is measured: the `kiln` binary of 528f401ce9
with `-fkiln-dump-written-refs -fkiln-written-ref-keys` on each program, C++20 and C++23 with equal
answers. For the rows marked * the program is rebuilt by hand from the test's text.

| Test | Construct | Skipped text (the front end's reason) | Pair in the test |
|---|---|---|---|
| `equal` `_/wp3775-parenthesised-requires-spine` | concept `(A && B) \|\| C`, A and B hold | C (`disjunct-after-satisfied`) | right |
| `gpat` `opt_a_retired_spine_pairs_…` * | `flag1<T> \|\| flag2<T>` in a concept and in two heads | `flag2<T>` (the same) | right |
| `differ` `_/operands-one-location-two-entities` | `requires (T *t) { mk(t); } \|\| sizeof(T) > 0` | `sizeof(T)` (the same) | wrong |
| `differ` `_/operands-spec-builtin-against-failed-requirement` | `requires (T t) { t + t; } \|\| sizeof(T) > 0` | `sizeof(T)` (the same) | wrong |
| `subst_additional_kinds` `satisfaction_distinguishes_…` * | `T::gate && (ATOM)`, gate false | ATOM (`conjunct-after-unsatisfied`) | wrong |
| `differ` `_/subst-failed-var-partial-ambiguity`, lib `wp136_its_kin_all_seven_cases` | `decltype(v<T, int>)`, the partial specialisations of `v` ambiguous | `T` in `v<T, int>` (`unknown`) | wrong; lib: one image |
| lib `wp136_kinds_1_to_3` (`trapped-narrowing`) | `decltype(int{t})` with a `double` | `t` (`unknown`) | one image |
| `subst_partial_match` `attempts::`, ten tests * (all but the next row) | `Select<T, Void<typename T::first, typename T::missing>, Void<typename T::last>>`, `missing` is not there | `last` (`unknown`) | right in `failed_lookup_keeps_its_evidence_…`; the others are wrong pairs or one edited image |
| `attempts::failed_adl_lookup_carries_…` * | `result<T, Void<decltype(pick(T{}))>>`, no `pick` | the bare `T` of the argument list (`unknown`) | right |
| `subst_additional_kinds` `failed_attempts::complete_failed_…` * | an alias, default argument or non-type parameter type with a missing nested type, used in `pick<T, …>` | the bare `T` of `pick<T, …>` (`unknown`); the key of the alias itself stays complete | right |
| `template_head_spec_rows` both `wp350_…_miss_…` | `P<T, void_t<decltype(dv<T *>()->~X())>>`, the match fails | the bare `T` of `P<T, …>` (`unknown`) | right (against itself) |

The two `wp350` tests lose something else besides: the front end no longer reports the row miss that they are about
(`kiln/spec-row-miss` of a discarded substitution). They need another program.

**Does it end as refused right code?**
- Under the strict comparison, yes: each right pair above is no longer `verified`.
- Under the acceptance by outcome, probably not. This is read, not measured. `substitution/unaccounted` is on the list of causes that
  `slip_verify/src/outcome.rs` waives (rule R3) when the unit is equal in both images (R4). In the `gpat` log all three findings are
  `DerivedIndeterminate` with equal digests before and after, which is that case. No `slip` binary of this front end was run on
  these programs; the pin package should run the right pairs through `verify` once.

**Two points for the pin package**
- The front end counts a skipped operand of a constraint because an edit of a concept that is named only there can change which
  overload is the more constrained one, and no row shows it. Slip waives exactly this cause. So the new account does not by itself
  protect against that edit. One wrong image decides it; I have not tried it, at either pin.
- The bare `T` in `X<T, void_t<…>>` whose match fails is the ordinary detection idiom, so many observers will move from `verified` to
  verified by outcome. The front end lists the case itself as "counted although nothing is known to depend on it", so it is a
  possible request to it.

### 3. Tables

`tables` `against_kiln`: no row for the three fields above nor for the field `lexical_lists` of `Ast`; no heading for the new types
`kiln_ast::stmt::ExpansionCount`, `kiln_ast::lexical_lists::LexicalLists`, `PlacedMember`, `Restored`. `generated_file_is_current`: the
trial's edit of the pins.
