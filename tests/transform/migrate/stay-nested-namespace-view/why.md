09 §2, §4, §5.1 M3: views are per namespace at every depth; a stayer inside a
nested namespace (`legacy::detail::Stayer`) stays in `legacy::detail` while
siblings move to `acme::detail`.
Pre-image: `legacy::detail` declares `Mover`, `Stayer` (pinned by S3), `After`.
Post-image: `Mover` and `After` move to `acme::detail`; `Stayer` is wrapped in
`legacy::detail` closing and reopening both levels. Wrong edit: moving `Stayer`
to `acme::detail` breaks `static_assert(legacy::detail::Stayer::v == 2)`.
