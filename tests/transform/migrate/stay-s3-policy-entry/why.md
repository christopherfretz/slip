09 §4 S3, §3.1, §5.1 M3, §6.2 R4: an entity named by `stay` in the policy file
stays in the old root even though it is owned and defined.
Pre-image: `moved()`, `pinned()`, and `caller()` live in `namespace legacy`;
`policy.txt` pins `legacy::pinned()`.
Post-image: `pinned` is wrapped in `legacy` (M3), `moved` and `caller` move to
`acme`, `caller` qualifies `legacy::pinned()` (R4) and keeps `moved()` (R2(b)).
Wrong edit: moving `pinned` breaks `static_assert(legacy::pinned() == 2)`.
