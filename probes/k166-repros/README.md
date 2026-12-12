# Repros: spellings Kiln's in-place projection refuses (WP-405)

WP-405 asks Kiln, in the plan's in-place projection (`RequalSession`), every
spelling question Slip used to answer in its own namespace view. These are
the groups of refusals left in Slip's end-to-end tests at the -161 Kiln
pin (8842b9f30). Each directory has `src/` (the owned sources, with
`src/dep/` read-only when present), `rule` (`<from> <to>`), `policy.txt`, and a
README with the expected spelling and the refusal with its session
constructor.

- `g1-split-nominee-directive`: `QualifierUnstable` on a directive whose
  nominee keeps a part on each side (WP-351 pairs).
- `g2-nested-rule`: no input form for a nested rule (`outer::legacy` to
  `outer::acme`); also the `rename-sys` breadth shape.
- `g3-split-session-refused`: `with_split_segments` refused whole
  (`NoEvidence`), so every spelling in the unit refuses.
- `g4-stringized-landing`, `g4-pasted-landing`: `LandingStringized` and
  `LandingPasted` on macro landings Slip proves by overlay or writes in the
  replacement list.
- `g5-rooted-after-cast`: `QualifierGlues` on a rooted spelling after a C-style
  cast's `)`, the only form left once the unrooted ones get `NoEvidence`
  through the directives.
- `g6-out-of-line-mover-definition`: `QualifierUnstable` on the qualified
  out-of-line definition of a mover in a split namespace.
- `g7-inline-elided-new-namespace`: no way to propose the inline-elided
  spelling when the projected owner is a namespace the projection creates.
- `g8-bitmask-post-only-candidate`: not a Kiln request. Two verify
  `derived_changed` records of a candidate only the post image considers,
  removed by SFINAE (a verify grading gap, WP-159's class), with two minimal
  shapes that verify.

Run one with a built `slip`:

    SLIP=path/to/slip CXX=clang++ ./run.sh g1-split-nominee-directive

It prints each refused site of every round as
`<reason> <file>+<lo>..<hi> '<text>' spell=<Kiln reason>@<session constructor>`.
