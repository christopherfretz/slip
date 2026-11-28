09 §3.1, §4 S5, §20 (WP-178 ruling 4): `allow-overload` is withdrawn; only
`stay`, `moves`, and `adl-hook` are valid policy entry kinds. Any other line is
an input error of the run (status 3,
`slip: policy: allow-overload legacy::swap: unknown entry`), found before round 0.
Pre-image: owned `legacy::Item` and `legacy::swap`; `policy.txt` contains
`allow-overload legacy::swap`.
Expected outcome: input error (status 3) with the unknown-entry diagnostic.
