09 §6.2 R11: when an owned mover (`legacy::helper`) arrives in `acme` before
an unqualified reference to `::helper()` inside a read-only file in `acme`, the
read-only file cannot be edited, so R11 refuses `not_owned` pinning the mover.
Pre-image: global `helper() == 1`, owned `legacy::helper() == 2`, then read-only
`dep/acme_user.h` defining `acme::dep_user()` returning `helper()` (`== 1`).
Expected refusal: `refuse(not_owned)` at `dep/acme_user.h:3:35` pinning
`legacy::helper()`. Wrong edit: moving `helper` makes `acme::dep_user()` return 2.
