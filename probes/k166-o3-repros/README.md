# Repros: `kiln_qualifier_unstable` and `kiln_qualifier_glues` in lib-support-slice (WP-405 -166)

The two Kiln reasons left pinning entities in the lib-support-slice
measurement of -166 merged onto -183, with Kiln at 231d42a34 plus the WP-5191
head 735df7214 (class-with-base lookup). One minimal repro per class. Each
directory has `src/`, `rule` (`<from> <to>`), `policy.txt` and a README with
the expected spelling, what Kiln answers, and the Kiln function and condition.

How the classes were found: single-unit `migrate run` probes on the slice's
units, with a local build that records which Kiln check returned the reason
(never pushed), matched against the slice's site lists. Probed sample: 287 of
the 528 `kiln_qualifier_unstable` sites and 47 of the 101
`kiln_qualifier_glues` sites. Counts are sites in that sample.

`kiln_qualifier_unstable` (287 sites):

- `q1-split-redecl-unwrapped-opening` (~146): not a Kiln request.
  `NsViewError::SplitRedeclaration` from `projected_entity_owner`: a moving
  class's forward declaration stays in an opening whose wrap Slip refuses
  (`stay_not_honoured: cond_imbalance`), so its redeclarations project to
  different scopes. Slip-side: the wrap refusal.
- `../k166-repros/g6-out-of-line-mover-definition` (~85, plus ~14 glue
  sites whose relative form gets this): `check_declarative_ownership`
  returns `Unowned` for a qualified out-of-line definition of a mover at
  file scope (`int sys::ExecuteAndWait(...)`). Already filed (g6).
- `q2-found-set-overloads` (29): `check_after_found_set`: the expected set
  for an unqualified call is the selected overload only, the found set
  after the edit is the whole overload set.
- `q3-adl-call-co-overload` (8): `check_qualified_candidates`
  (`requal/adl_call.rs`): an overload in the selected function's own
  namespace, not an associated one, counts as an extra candidate.
- `q4-split-overload-routes` (6): `projected_ref_owner`: the reference's
  routes reach overloads that project to different owners.
- `q5-member-of-carried-class` (5): `check_member_class_placement`: every
  redeclaration of the class is in a renamed opening (`all_carried`).
- `../k166-repros/g1-split-nominee-directive` (5): `SplitRedeclaration`
  from `projected_namespace_owner` (real and moved openings of the
  nominee). Already filed (g1).
- Mixed (3): rooted form glues, relative form refused on a path the probe
  does not record.

`kiln_qualifier_glues` (33 sites whose relative form is refused with
`NoEvidence`; the other 14 are above under g6):

- `q6-glue-after-identifier` (25): `check_root_boundary`: the token before
  the added `::` is an identifier that `is_root_keyword` does not list
  (`friend`, `constexpr`, `public`, ...).
- `q7-glue-after-rparen` (8): `check_root_boundary`: a `)` that is not a
  cast boundary (an `if` condition, a placement-new's arguments).

Run one with a built `slip`:

    SLIP=path/to/slip CXX=clang++ ./run.sh q2-found-set-overloads

It prints each refused site of every round as
`<reason> <file>+<lo>..<hi> '<text>' spell=<Kiln reason>@<session constructor>`.
