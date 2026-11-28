09 §6.2 R9, §11.2, §11.3, §20 (M4-R1a interim; WP-178 ruling 6): interim twin of
`dependent-split-context-moves-refused` before M4-R6 lands; because no qualifier
may be written on a dependent name, the pin set includes both the moving members
of the found set and moving `ctx(p)` in first-declaration order.
Pre-image: same as `dependent-split-context-moves-refused`.
Expected refusal: `refuse(dependent)` at `a.cpp:11:10` pinning
`legacy::helper(legacy::Mine), legacy::call`. Fail-closed: the interim walk
cannot resolve dependent found sets (here the naive edit also breaks one call).
