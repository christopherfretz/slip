# Could-find rows on template patterns: released by the compiled code (extension of WP-799)

Design only. Proof head `735c2fd66b14` (Slip), front end `4b3c3cae9c1e`. Paths are in `slip/`.

## 0. Not closed (read first)

1. NOT MEASURED: that the rows of run 2 have equal `relaxed` digests. The rule needs the front end to admit
   each differing set as a site (`gpat::join_set_entries` gives `SetJoin::Pattern`). If they are `NotAdmitted`
   the rule frees nothing. Work item A0 measures it before any code.
2. A pattern that no reader instantiates is released on the reader's equal code and listed. By the owner's
   ruling that is no wrong program in a closed world; nothing is compared for the row itself.
3. A selection that the front end neither records (`SpecRef`) nor reports missing (`spec_misses`), in an
   instantiation that leaves no code, type, value or diagnostic in the reader: no record after the edit shows
   it. I found no program for it. The reviewer attacks it first (§6.5).
4. Not read to the end: `IdentifierInfo::isStr` (16 readers; in `memcmp(..) == 0` the left operand is
   type-dependent, so the count after the `IntegerLiteral` is most likely the set of `operator==`, the same
   class: test A8 settles it), the 4 other edited-file rows, and why the 49 using-directive pairs were not
   cleared in run 2 (no counter in the report).

## 1. What the row is

A `changed` finding on a declared unit whose strict stream holds a set that an unresolved lookup found at the
definition: `expr_dep::unresolved_lookup_expr` (calls), `templ::expr_maps` (`oper_lookups`, the set of operators,
written after the operands; the reports call it the DeclRefExpr count), the fact list. Each goes through
`Walk::relax_set_candidate` (`slip_digest/src/relax.rs`).

Front end and Slip already tell set and body apart. `RelaxedUnit` (`slip_model/src/relaxed.rs`): `frame` = the
unit without the payloads of admitted sites; `relaxed` = `frame` + the selection rows of every specialization
of this reader at these lookups (`gpat::encode_sel_rows`, from `SpecRef` rows); `sites[].elems` = the sets.
`compare::try_step_2r` already establishes "equal but for sets, and every specialization selected the same"
(`pre_u.relaxed == post_u.relaxed`, equal site count). It then refuses in `differing_elems_pass`, which judges
each gained or lost element by a class (`SCOPED_*`, `hider`, `main`, `owned`): a prediction of what an
instantiation elsewhere would bind. That refused `raw_ostream.h:427` (a gained `SCOPED_STAYER` never passes).
Missing today: a result "only the class check refused"; a path for a `changed` row to the comparison
(`outcome::undecided` ends at `_ => return None`: a definite refusal, never compiled); a place for a pattern
row (`sites::Reader::row` takes the pattern: `use/unknown`); pairing of an unnamed declaration.

## 2. The rule

A row is a **sets-only row** when step 2r finds one unit per side, the same class, both `RelaxedUnit`s, equal
`relaxed`, equal site count and kinds, every string site passing as today, every differing set site with
`keep` false and its payload bound to its `elems`, a used namespace rule, and at least one set site that only
`differing_elems_pass` refuses.

It stays `changed`, but is no definite refusal: `outcome::undecided` counts it as a row that differs, like
`derived_changed`, so the reader reaches the comparison. It is released only under WP-799 conditions 2 to 4
(closed world, the reader's compiled code equal, place class known). Step 2r's own acceptances stay. Nothing
is accepted without the comparison.

- No test "is a function template": a set site exists only at a dependent unresolved lookup, and that record
  is the boundary. A member of a class template (`PointerIntPair::operator==`), a member template of a stayer,
  a variable template's initializer are one class; an inline function that is no template can never be one.
- No subset, ownership or "file not edited" condition. Gained and lost elements both qualify (the
  `DiagnosticBuilder::operator<<` rows lose keys). Equal `relaxed` in mapped keys says that the pattern's own
  text did not change, in an edited file as in a read-only one.
- "Only sets differ" is kept: it is free and makes the uninstantiated case listable. Selection equality is the
  early refusal; the code is the proof.
- Still `changed` and refused, each a counted hold: a non-dependent name that binds elsewhere; a
  specialization that selects another function or exists in one image only; a set in a nested stream (a type,
  key or profile: `decltype(f(v))` in a signature); qualified and closed sets, the S6 exclusions, sets not
  marked whole; `keep` sites; several units of one key; open world.

Two more kinds, same proof:
- **Assertion pair (B1).** A `static_assert` has a content key (`keys.rs`), so a set in it changes its key
  (`removed` + `added`) and its class is `changed` (the member list names the key). No positional key exists;
  keying by `frame` is not possible (the map walk has no relax tables). The pairing record is the class's
  relaxed stream: a member assertion with a relaxed unit is written there as its `relaxed` digest in place of
  its key (two alike in one class stay strict). Class and pair are sets-only rows, never accepted by verify.
- **Directive pair (B2).** `verify_job::cleared_nominations` already pairs a removed with an added
  using-directive (`DirectiveOccurrence.whole`, same files, one candidate, not `moved_parent`) and waives it
  only on the front end's `Clear`. A pair that meets all but `Clear` is a row that differs. A directive is only
  what later lookups could find, and each of those is compared anyway: a non-dependent name in the unit that
  writes it (a direct row), a dependent one by its set site, selections and code. `moved_parent` stays refused.

## 3. The place class

In `slip_digest/src/sites.rs`. The places of a sets-only key are the specializations with a live `SpecRef` row
(not `SPEC_DEAD`) at an entry whose `enclosing` declaration is the unit's entity or lies inside it
(`written_refs.specs_by_entry()`, then `ctx()` upwards as `function_units` does). Each goes through the
existing `holder()` / `compiled()`: a function specialization is `Compiled` or `NotCompiled`, a class
specialization is `Class`. No row: one `NotCompiled` holder at the pattern, so `CompiledHere::judge` gives
`compiled_by_another_reader` or `compiled_by_no_reader`. A `spec_miss` at such an entry, or tables off:
`place_not_known`, held. A directive pair: one `Compiled` holder at the directive (it has no code; what it
serves has rows of its own). The class makes the list and `--hold-unseen-rows`; the proof is the reader's whole
code. WP-799's emission fallback stays: unknown emission or use holds, which is over-refusal to count, not
unsoundness. The front end's `instantiation_verdict` is not used (operator sites only).

## 4. Wrong programs, and what refuses each

| Program | Refused by |
|---|---|
| a gained candidate is the better match in an instantiation here | `sel` differs, so `relaxed` differs: stays `changed` in `try_step_2r`; also the derived unit and the code |
| a lost candidate was the selected one and ADL does not find it | the same; or the image does not parse |
| only at `-O2` | the comparison runs the reader's own command |
| only in another reader | its own row, selections and comparison; an image needs every reader |
| only in a constant | the value is in a type, a specialization key or a declaration's digest (direct row), a diagnostic or the code |
| in an unevaluated operand or a signature | nested stream, no site: `changed`, refused |
| a `static_assert` whose operator changes | image does not parse, or `sel` differs and no pair forms |
| a name after a using-directive binds elsewhere | the unit that writes it is `changed` with no set site |
| set becomes empty (`getOSDefines`) | where instantiated: no parse, or `sel` differs. Where not: listed; the image falls with the reader that instantiates |
| a pattern nobody instantiates | not refused: released and listed (ruling, §0) |

## 5. How the trial did it

`634ffccbd6cf` / `77a8e1db7eac`, `slip_verify/src/compare.rs`: `differing_elems_pass` passed
`SCOPED_NON_MOVING | SCOPED_STAYER if owned` also when gained, and `try_step_2r` set
`owned = cx.closed_world.is_some()` (both marked THROWAWAY). Verify ACCEPTED the row by itself, on the premise
that every instantiation is seen; the comparison was asked only for unwitnessed sites (`Reason::PatternResidue`,
`run/migration.rs::undecided_but_for_the_run`). Assertions: `PendingEdit::Members` / `SiteKind::Member` in
`slip_digest/src/relax.rs`, the `settled` block in `compare.rs`. Unsound: acceptance by an advance premise with
no code compared; and its judge called strings equal and matched functions by printed name. Kept: the
member-site idea, as new code.

## 6. The package: three units (A; then B1 and B2 on A)

A alone can release at most the 4 readers with only pattern rows. The other 47 all have removed/added pairs:
they need B1 and B2 too, and the engine's narrow hold for the gain to show.

### 6.1 Work items

- A0. Measure first, on test A1 and on one kept reader of run 2: `digest.relax.sites.sets`, `.not_admitted`,
  `verify.relaxed.refused`. Sets not admitted: stop, report the join's reason (§6.6).
- A1. `slip_verify/src/compare.rs`: `site_passes` gives a third answer when only `differing_elems_pass`
  refuses; `try_step_2r` returns accepted, sets-only or refused; `Comparison.sets_only` (keys ascending).
  Counters `verify.relaxed.sets_only`, `.gained`, `.lost`; holds as `verify.relaxed.refused.{no_unit,digest,keep,site}`.
- A2. `slip_verify/src/outcome.rs::undecided`: one more argument; a `Changed` whose key is in the list is a
  row that differs. Every other `Changed` still returns `None`.
- A3. `slip_cli/src/verify_job.rs`, `verify_job/differing.rs::candidates`: pass the list, ask sites for these
  keys. The row follows `derived_changed` to `Report::migration_undecided` and `second::settle_undecided`.
- A4. `slip_digest/src/sites.rs`: the places of §3 (`sites()` gets the pattern keys as a second list).
- A5. `slip_cli/src/migrate_run/second/rows.rs`: `row: "changed"`, `why: "sets of unresolved lookups only"`;
  classes and `released_by_code_comparison` unchanged.
- B1. `slip_digest/src/relax.rs`, `slip_model/src/relaxed.rs`: member site (kind 3) as in §2. `compare.rs`:
  for a `changed` class with equal `relaxed`, each differing member site names a pair (gone, new): one unit
  each, gone only before, new only after, operand units equal, step 2r on the pair accepted or sets-only.
  Class and pair go to `Comparison.sets_only`; `undecided` consumes `removed` and `added` as one row.
- B2. First report `verify.findings.nominations_witnessed`, `nomination_gap.*`,
  `nomination_excluded.moved_parent` on the test. `cleared_nominations` also returns the pairs that fail only
  on `Clear`; `undecided` consumes both sides as one row; counter `verify.findings.nominations_paired`.

### 6.2 Sentences that change in `spec/landed/migrate/WP-799.md`

- §1 item 1 gains: "or a `changed` row of a declaration whose two values have equal relaxed digests
  (`spec/digest.md` §8.1): they differ only in the sets that unresolved lookups in it found at its definition,
  and every specialization of it in this reader selected the same; or a `removed` and an `added` row that are
  one unnamed declaration: an assertion that its class lists with equal relaxed digests, or a using-directive
  that is paired and not cleared."
- §1, in place of the direct-difference sentence: "A callee, a type, a chosen specialization or a value of a
  declaration that differs is a direct difference and refuses. The set of what an unresolved lookup could find
  is none of these."
- §2 gains: "The places of such a row are the specializations for which the front end recorded a selection at
  one of its lookups. With none, the pattern is a place that no command compiles. With a selection the front
  end missed, the place is not known. A using-directive's place is the reader."
- §4 gains: "A pattern that no reader instantiates is released on the reader's equal code and listed;
  `--hold-unseen-rows` holds it." `spec/verify.md` §4 step 2r gains: "Where the relaxed digests are equal and
  only the classes of the elements refuse, the row is marked sets-only. It stays `changed`."

### 6.3 Tests (`crates/slip_cli/tests/migrate_run/could_find_rows.rs`; closed world, engine)

Shape: read-only `namespace lib` (the destination, populated) with `struct OS { OS &operator<<(int); }` and
`template <class S, class T> S &&put(S &&s, const T &v) { s << v; return static_cast<S &&>(s); }`; owned
`namespace app` moves to `lib` and is included before the pattern.
- A1 `gained_operator_set_is_released_by_equal_code`: app has `lib::OS &operator<<(lib::OS &, Kind)`, the
  reader calls `lib::put(o, 1)`. All movers move; the row is listed `row: "changed"`, class `compiled_here`;
  `verify.relaxed.sets_only` 1, `.gained` 1; the result builds.
- A2 `gained_candidate_that_is_selected_refuses`: app has `operator<<(lib::OS &, long)`, the reader calls
  `put(o, 1L)`. `sets_only` 0; refused by verify, not compiled; the operator stays; the result builds.
- A3 `pattern_nobody_instantiates_is_listed`: A1 without the call. Class `compiled_by_no_reader`; with
  `--hold-unseen-rows` the mover stays.
- A4 `set_in_a_signature_refuses`: `template <class T> auto show(const T &v) -> decltype(emit(v))` with a
  gained `emit`. Refused, `sets_only` 0.
- A5 `lost_candidate_on_an_owned_stayer_is_released`: pinned `app::Builder` with `template <class T> const
  Builder &operator<<(const T &v) const { sink() << v; return *this; }`, a moved `operator<<(Sink &, Null)`,
  the reader streams an `int`. Released, `.lost` 1.
- A6 `lost_candidate_that_was_selected_refuses`: the moved operator takes `long`, `Sink` stays, the reader
  streams `1L`. Refused; the operator stays.
- A7 `member_of_a_class_template_is_released`: `template <class P> struct Pair { P v; bool operator==(const
  Pair &r) const { return v == r.v; } };` with a gained `operator==`.
- A8 `operator_set_after_a_literal_operand`: `template <unsigned long N> bool is(const char (&s)[N]) const {
  return cmp(name(), s, N - 1) == 0; }`. Says what the row is; released if sets-only.
- A9 `set_becomes_empty`: two readers, one instantiates. Image not published; the callee stays.
- B1 `assertion_in_a_class_template_is_one_row` (class `site_is_a_class`), `two_alike_assertions_stay_strict`,
  `assertion_that_changes_refuses`. B2 `directive_pair_goes_to_the_comparison`,
  `name_after_the_directive_that_rebinds_refuses`, `directive_under_a_moved_namespace_refuses`.
- Unit tests: `outcome.rs` `sets_only_changed_is_a_row_that_differs`, `other_changed_still_refuses`;
  `compare.rs` `keep_site_still_refuses`, `unequal_relaxed_still_refuses`; `sites.rs`
  `pattern_places_are_its_specializations`, `spec_miss_is_not_known`.

### 6.4 Holds the rule keeps, and the 47

Counted by `verify.relaxed.refused.*` (no relaxed unit, unequal `relaxed`, `keep`, a refused string site),
plus `place_not_known`, `moved_parent` pairs, and readers whose code differs or has no answer. Of the 47,
still refused after A, B1 and B2: a reader with any row of §2's refused list (the 4 other edited-file rows
until read; `isStr`'s 16 readers if A8 says it is no set); the 3 `getOSDefines` readers if they instantiate
it; a reader whose pair does not form. The 3 readers with unequal `derived_indeterminate` rows are WP-799's
own kind and reach the comparison already. How many readers that leaves cannot be counted from the reports:
A0 and the B2 counters give it.

### 6.5 What the reviewer attacks first

A selection with no `SpecRef` row and no miss (a default member initializer, a `noexcept`, a lambda in the
pattern, a constexpr-only use, a deduction guide): each must refuse or hold. A difference that equal `relaxed`
hides (anything but a set inside a site's payload). A reader accepted without `Covered`; open world;
`--records-only`. Pairing: two alike assertions, a directive pair whose files differ. `getOSDefines` (A9).

### 6.6 Front end

No new record. Only if A0 shows the sets are not admitted: "For every dependent call or operator in a pattern,
say whether its definition set is whole, and give its pattern node", with the `lib::put` shape of §6.3 and one
operator declared before it. Until then such rows stay `changed` and refuse, as today.
