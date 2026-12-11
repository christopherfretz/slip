`spec/migrate.md` §4.2, §4.3 (S3, arm `outside_only`), §7: `only legacy::g` names one
entity; it alone moves to `acme`.
Pre-image: `a`, `g` and `b` in `legacy`; `g` calls `a`, `b` calls `g`.
Post-image: `g` is wrapped out into `acme` and names `legacy::a`; `b` stays and names
`acme::g`; the global `static_assert` names `acme::g`.
Wrong edit: moving `a` or `b` (outside the allow-list).
