09 §6.2 R12, R1, §11.2: R12 is tested after R1, so a crossing expansion
(`QUAL(mine)`) in a read-only file whose referent moves is R1's `not_owned`
(not `crossing`), anchored at the outermost invocation in the expanding file.
Pre-image: owned `qual.h` defining `#define QUAL(x) legacy::x`; owned
`legacy::mine == 4`; read-only `dep/ro.h` expanding `QUAL(mine)`.
Expected refusal: `refuse(not_owned)` at `dep/ro.h:3:33` pinning `legacy::mine`.
Wrong edit: moving `mine` to `acme` breaks `ro_use()` in read-only `dep/ro.h`.
