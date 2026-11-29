09 §7 U3, §5.1 M6, §6.2 R3/R4 (review 1 `s04`): a namespace alias inside a
moving block moves as bytes; its target (`detail`) is a written name subject to
R2/R3/R4, so when U3 assigns it the stayers' view `legacy::detail`, the target is
respelled from the root (`legacy::detail`) and mover use `D::X` becomes `acme::detail::X`.
Pre-image: read-only `acme::detail::Y == 2` and `legacy::detail::Y == 1`; owned
`legacy::detail::X == 10`, `namespace D = detail;`, `g()` returning `D::X + D::Y == 11`.
Post-image: `namespace D = legacy::detail;` and `acme::detail::X + D::Y == 11`.
Wrong edit: keeping `namespace D = detail;` finds `acme::detail::Y == 2` (sum 12).
