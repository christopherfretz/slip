09 §4 S4 (b), §5.1 M4, §20 (WP-178 ruling 1): an owned function template
`template <class T> int hook(const T&)` has an empty `signatures` associated set,
but S4 (b) reads the `adl-uses` row's associated set `{legacy::Dep}` from
`dep::call(legacy::Dep{6})` and holds `hook` in `legacy`.
Pre-image: read-only `legacy::Dep` and `dep::call<T>`; owned `legacy::hook<T>`
and sibling `legacy::other()`.
Post-image: `hook` stays in `legacy` (M4), `other` moves to `acme`.
Wrong edit: moving `hook` to `acme` breaks `dep::call(legacy::Dep{6})`.
