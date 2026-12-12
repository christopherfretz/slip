# Group 17: an elaborated tag whose declaration moves into a created namespace

Rule: `--from legacy --to acme`, policy `stay legacy::S`.

`S` stays in `legacy`; `enum Flag` moves to `acme`, a namespace the
projection creates. `S::get` writes the elaborated `enum Flag`.

Seen (Kiln a3e1ff69e): `Flag` (a.h+72..76) refused `NoEvidence` in
`with_split_segments`. Kiln's answer: `tag_at` (the elaborated-tag hazard
check) refuses with `NsViewError::Unanswerable(Flag)` when a redeclaration of
the found tag lies in a namespace the split creates (`NsRef::New`).

Expected: `enum acme::Flag` (the elaborated spelling of the moved enum), or a
tag answer for a tag in a created namespace.

Lib/Support: `CommandLine.h`'s `enum ValueExpected`, `enum NumOccurrencesFlag`,
`enum OptionHidden`, `enum FormattingFlags`, `enum MiscFlags` uses in
`cl::Option` (12 of the 1098 attributed sites).
