09 §3.1, §4 S5, §20 (WP-178 ruling 4): `allow-overload` is withdrawn; only
`stay`, `moves`, and `adl-hook` are valid policy entry kinds. Any other line is
an error of the run (`policy: allow-overload legacy::swap: unknown entry`),
detected before round 0 (exit status 2, usage error, tree untouched).
Pre-image: owned `legacy::Item` and `legacy::swap`; `policy.txt` contains
`allow-overload legacy::swap`.
Expected outcome: usage error (status 2) with the unknown-entry diagnostic.
