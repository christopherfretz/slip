03 §7 hazard 13, 09 §9.1 (tier 2r), §6.2 R1/R8: a macro defined in a
read-only file whose body spells `legacy::mine` as a use cannot be edited, so
expanding it on a mover is refused `macro_body` pinning `legacy::mine`.
Pre-image: owned `legacy::mine == 5`; read-only `dep/macro.h` defines
`#define USE_MINE() legacy::mine`; `g()` expands `USE_MINE()`.
Expected refusal: `refuse(macro_body)` at `dep/macro.h:2:20` pinning `legacy::mine`.
Wrong edit: moving `mine` to `acme` breaks `USE_MINE()`.
