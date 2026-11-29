09 §4 S4 (b), §5.1 M4, §20 (WP-178 ruling 1): `hook` is not in the default
`adl-hook` list, so S4 (a) does not apply, but a per-specialisation `Adl` use in
read-only `dep::call(legacy::Dep{6})` has associated set `{legacy::Dep}`, so S4
(b) holds `legacy::hook` in `legacy` while sibling `other()` moves.
Pre-image: read-only `legacy::Dep` and `dep::call<T>`; owned `legacy::hook(const
Dep&)` and `legacy::other()`.
Post-image: `hook` stays in `legacy` (M4), `other` moves to `acme`.
Wrong edit: moving `hook` to `acme` breaks `dep::call(legacy::Dep{6})`.
