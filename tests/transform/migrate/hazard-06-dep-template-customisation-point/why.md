03 §7 hazard 6, 09 §4 S4, §6.2 R1: a customisation point (`hash_value`)
called from a read-only dependency template (`dep::hash_it`) on staying
`legacy::Dep` is kept in `legacy` by S4 so the template instantiation still finds it.
Pre-image: read-only `legacy::Dep` and `dep::hash_it(T)`; owned `legacy::hash_value`
and `legacy::mover()`.
Post-image: `hash_value` stays in `legacy` (M4), `mover()` moves to `acme`, and
`dep::hash_it(legacy::Dep{5}) == 10` holds. Wrong edit: moving `hash_value` breaks ADL.
