09 §6.2 R1: read-only files are never edited; a reference in a read-only file
to a mover (`legacy::mine`) is refused `not_owned` with pin set `{legacy::mine}`.
Pre-image: owned `a.cpp` defines `legacy::mine == 7`, then includes read-only
`dep/user.h` which reads `legacy::mine`.
Expected refusal: `refuse(not_owned)` at `dep/user.h:2:33` pinning `legacy::mine`.
Wrong edit: moving `mine` to `acme` without editing `dep/user.h` breaks `ro_use()`.
