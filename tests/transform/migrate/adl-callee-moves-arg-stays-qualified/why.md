09 §6.2 R6a (i), R4, §4 S4: a non-hook function whose only call is `Both`
(not `Adl` alone) moves even though its parameter `legacy::Dep` stays; from a
staying context `legacy::caller()`, R6a (i) fails and R4 qualifies `acme::fn(d)`.
Pre-image: read-only `legacy::Dep`; owned `legacy::fn(Dep)` (moves) and pinned
`legacy::caller()` (stays, S3) calling `fn(d)` (`how = Both`).
Post-image: `fn` moves to `acme`, `caller` stays in `legacy` (M2), and `fn(d)`
becomes `acme::fn(d)`. Wrong edit: keeping `fn(d)` unqualified fails to compile.
