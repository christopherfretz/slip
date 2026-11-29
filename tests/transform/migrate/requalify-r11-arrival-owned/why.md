09 §6.2 R11, R5 (c3), R4: a mover declared before a resident in `acme`
arrives in `acme` post-image, putting its identifier in `capture(F)` (c3) so the
resident's unqualified call to global `::helper()` is respelled to `::helper()`.
Pre-image: global `helper() == 1`, owned mover `legacy::helper() == 2`, and owned
resident `acme::resident()` calling `helper()` (`== 1`).
Post-image: `acme::resident()` calls `::helper()` (R11 + R4). Wrong edit: leaving
`helper()` unqualified calls arriving `acme::helper() == 2`, failing `static_assert`.
