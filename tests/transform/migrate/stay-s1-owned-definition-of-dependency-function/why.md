09 §4 S1, §5.1 M4: an owned definition of a function declared in a read-only
dependency header is a dependency entity (S1) and stays in the old root.
Pre-image: `dep/api.h` declares `legacy::dep_hook(int)`; `a.cpp` defines
`dep_hook` and owned `mine` in one block.
Post-image: `dep_hook` stays in `legacy` (M4 keeps the opening header and
inserts `} namespace acme {` before `mine`); `mine` moves to `acme`. Wrong edit:
moving `dep_hook` to `acme` leaves `legacy::dep_hook` undefined and breaks
`static_assert(legacy::dep_hook(1) == 2)`.
