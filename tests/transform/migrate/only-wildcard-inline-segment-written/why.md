`spec/migrate.md` §4.2, §7: a wildcard's path is the namespace path as its openings
write it, inline segments included (resolution as for `stay <namespace>::*`).
`only legacy::v1::sys::*` binds `f`, which moves to `acme::v1::sys`; `g` is outside the
allow-list and stays (S3, `outside_only`), and names `acme::v1::sys::f` (WP-405: the replaced root Kiln certifies, rung 1).
`only-wildcard-inline-segment-elided-names-nothing` is the same tree with the inline
segment left out of the path.
Wrong edit: moving `g`, or leaving `f` behind.
