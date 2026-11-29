09 §6.2 R9, §12.3 G-dep (`notes/m4-trusted-base-gaps.md` §3.3): a dependent
call in an uninstantiated template whose found set stays (`legacy::helper`) is
qualified by R9; with no instantiation witness anywhere in the run, G-dep records
residue (`verified_with_residue`).
Pre-image: read-only `legacy::helper(T)`; uninstantiated `legacy::call(T)`.
Post-image: `helper(x)` becomes `legacy::helper(x)` with `allow: residue`.
