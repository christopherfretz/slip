09 §6.2 R5 (c1), R4: an identifier declared pre-image in the destination
enters `capture(F)`, so an unqualified reference to a global of that name in
moving code fails R2(b) and is qualified as `::name` by R4.
Pre-image: global `helper() == 1`; read-only `acme::helper() == 2`; moved
`legacy::g()` calls `helper()` (`== 1`).
Post-image: `helper()` becomes `::helper()`. Wrong edit: keeping `helper()`
unqualified calls `acme::helper() == 2`, failing `static_assert(acme::g() == 1)`.
