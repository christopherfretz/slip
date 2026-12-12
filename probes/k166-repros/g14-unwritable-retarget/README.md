# Group 14: a written directive kept while its nominee is renamed

Rule: `--from legacy --to acme`. Empty policy.

`b.cpp`'s only `legacy` opening moves (`g` moves), so Kiln's split renames
`legacy` there whole. Its `using namespace legacy;` reaches only movers, but
`acme` already has residents (`a.cpp`'s `acme::e`), so the plan keeps the
directive as written (the fold's `keep`): Slip writes no retarget and no pair.

Kiln's split reads a written directive whose nominee it renames as nominating
the renamed namespace (WP-5136), so the projection certified `g()` as written
through it, although the directive Slip writes nominates `legacy`, which the
image no longer declares (clang rejects `using namespace legacy;`).

Seen (Slip, before this group): `g()` kept, image ill-formed. Now Slip asks
Kiln, for each directive it leaves as written, whether the projection reads it
renamed: `respell_admissible_projected` replacing its whole nomination (the
nominee's name and its named qualifiers), rooted or not, certifies, which is
Kiln's own test for a renamed directive its lookups answer through. Here it
does, so every spelling of the unit refuses `projection_directive_edit`
(b.cpp+91..92 `g`), and round 2 pins `g`.

Request: an input for a written directive kept as written while the split
renames its nominee, so the projection reads it as Slip writes it (nominating
nothing, or the stayers' namespace), and the lookups through it answer for
that image instead of Slip refusing the unit.
