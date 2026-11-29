03 §7 hazard 6, 09 §4 S4 (a), §5.1 M4: S4 (a) twin of `hazard-06` where
`dep::hash_it` is not instantiated in any observer, so S4 (b) sees no ADL use
and S4 (a) alone keeps owned `legacy::hash_value(const Dep &)` in `legacy`.
Pre-image: read-only `legacy::Dep` and uninstantiated `dep::hash_it(T)`; owned
`legacy::hash_value(const Dep &)` and `legacy::mover()`; qualified call only.
Post-image: `hash_value` stays in `legacy` (S4 (a) + M4), `mover()` moves to
`acme`. Wrong edit: moving `hash_value` to `acme` is caught by bytes only
(S4 (a) keeps it for unrecorded ADL; the qualified call is R3's either way).
