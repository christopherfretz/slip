`spec/migrate.md` §4.2, §4.3 (S3, arm `outside_only`), §7: `only legacy::sys::*` is an
allow-list. The nested namespace `legacy::sys` moves to `acme::sys`; every other owned
unit under `legacy` (`base`, `user`) stays.
Pre-image: `base` and `user` in `legacy`, `f` and `Clock` in `legacy::sys`; `f` calls
`base` unqualified and `user` names `sys::f` and `sys::Clock` relatively.
Post-image: `sys` is written in `acme`; the staying runs keep `legacy`; `f` names
`legacy::base`, `user` names the movers through `acme::sys`, and the global
`static_assert` names `acme::sys::f`.
Wrong edit: moving `base` or `user` (outside the allow-list), or leaving any of
`legacy::sys` behind.
