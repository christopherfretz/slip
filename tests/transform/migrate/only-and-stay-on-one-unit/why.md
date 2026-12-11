`spec/migrate.md` §4.3: `stay` wins over `only`. `legacy::sys::keep` is bound by both
`only legacy::sys::*` and `stay legacy::sys::keep`, and stays; the rest of `legacy::sys`
moves; `legacy::top` is outside the allow-list and stays.
Post-image: `go` moves to `acme::sys` and names `legacy::sys::keep` and `legacy::top`;
`keep` is wrapped back into `legacy::sys`.
Wrong edit: moving `keep` (`only` would bind it; `stay` keeps it) or `top`.
