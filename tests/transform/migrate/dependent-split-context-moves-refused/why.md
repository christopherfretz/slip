09 §6.2 R9, §11.3, §20 (WP-178 ruling 6): `dependent-split-refused` without its
policy so `legacy::call` moves; for `dependent_split`, the pin set is the movers
of the found set (`legacy::helper(legacy::Mine)`) even when `ctx(p)` moves,
because pinning them puts the whole found set in `legacy` so R4 can qualify it.
Pre-image: read-only `legacy::Dep` and `legacy::helper(Dep)`; owned `legacy::Mine`,
`legacy::helper(Mine)`, and moving `legacy::call<T>` calling `helper(x)`.
Expected refusal: `refuse(dependent_split)` at `a.cpp:11:10` pinning
`legacy::helper(legacy::Mine)`. Wrong edit: qualifying to either side breaks one call.
