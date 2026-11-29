09 §7 U3, §6.2 R3/R4, §19 (review 1 `s04_alias_in_moved_block`): `namespace
D = detail;` moves as bytes with the block, and U3 assigns it the stayers' view
`legacy::detail`; because `detail` inside `acme` would find `acme::detail`, the
target is respelled `legacy::detail` and `D::X` becomes `acme::detail::X`.
Pre-image: read-only `acme::detail::Y == 2`, `legacy::detail::Y == 1`; owned
`legacy::detail::X == 10`, `D = detail`, `g() == 11`.
Post-image: `namespace D = legacy::detail;`, `acme::detail::X + D::Y == 11`.
Wrong edit (`s04`'s naive `POST`): keeping `D = detail` yields 12, failing `static_assert`.
