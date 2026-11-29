09 §7 U2, §5.1 M1/M6, §6.2 R3: a name found through a using-declaration is kept
when the using-declaration and `ctx(p)` are on the same side (both move here),
unlike `using-decl-u2-other-side` where R4 qualifies to the underlying entity.
Pre-image: read-only `ext::helper() == 7`; owned `namespace legacy` has
`using ext::helper;` and `caller()` calling `helper()`.
Post-image: `using ext::helper;` moves with the block (M6) into `acme`, and
`helper()` in `acme::caller()` is kept unqualified (U2); `static_assert` uses
`acme::caller()` (R3).
Wrong edit: over-qualifying `ext::helper()` is caught by bytes only; leaving
`using ext::helper;` in `legacy` fails to compile `helper()` in `acme::caller()`.
