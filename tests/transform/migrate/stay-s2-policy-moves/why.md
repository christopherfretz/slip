09 §4 S2, §3.1, §5.1 M1: a `moves` policy entry overrides S2 for a function
declared in owned code and defined in no observer.
Pre-image: `legacy::dead_decl()` has no definition; `policy.txt` lists
`moves legacy::dead_decl()`.
Post-image: `dead_decl` moves with `caller` to `acme` (M1), `dead_decl()` inside
`caller` is kept (R2(b)), and `&legacy::dead_decl` becomes `&acme::dead_decl`
(R3). Wrong edit: keeping `dead_decl` in `legacy` breaks `&acme::dead_decl`.
