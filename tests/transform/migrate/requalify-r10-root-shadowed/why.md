09 §6.2 R10, R5 (c1)/(c5): the root identifier written by R4 (`legacy`) is
itself a first identifier; when `acme` declares a nested `legacy`, `legacy` enters
`capture(F)` and R10 prefixes the written root with `::`.
Pre-image: read-only `::legacy::dep == 1` and `acme::legacy::dep == 2`; moved
`legacy::g()` returns `dep` (`== 1`).
Post-image: `dep` becomes `::legacy::dep` (R4 + R10). Wrong edit: writing
`legacy::dep` finds `acme::legacy::dep == 2`, failing `static_assert(acme::g() == 1)`.
