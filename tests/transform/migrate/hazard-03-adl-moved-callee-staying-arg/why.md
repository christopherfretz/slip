03 §7 hazard 3, 09 §6.2 R6a (i), R4, §4 S4: an unqualified call (`how = Both`)
to a moving function with a staying argument type from a staying context must
qualify the callee (`acme::op(d)`).
Pre-image: read-only `legacy::Dep`; owned `legacy::op(Dep)` (moves) and pinned
`legacy::caller()` (stays, S3) calling `op(d)`.
Post-image: `op` moves to `acme`, `caller` stays in `legacy` and qualifies
`acme::op(d)`. Wrong edit: keeping `op(d)` unqualified fails to compile.
