`spec/migrate.md` §4.3 (S3, arm `outside_only`): the seed covers TU-local units. Two
translation units each declare a TU-local `legacy::(anonymous)::helper`; `a.cpp` also
has an internal-linkage `legacy::twice`. `only legacy::api` moves `api` alone; both
`helper`s, `twice`, `seed` and `other` are outside the allow-list and stay.
Post-image: the second `legacy` block (holding `api` only) becomes `acme`, and `api`
names the staying `::legacy::seed`; the first block and `b.cpp` are unchanged.
Wrong edit: moving a TU-local unit the allow-list does not name (the run would have to
write a second, empty-named copy of it), or `seed` or `other`.
