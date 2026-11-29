09 §6.2 R5, §3.3 item 3: `capture(F)` is the union over all observers that
read owned file `F`, so both observers of `use.h` emit the same qualification.
Pre-image: `use.h` defines `legacy::g()` calling global `::helper() == 1`;
`obs1.cpp` includes only `use.h`, while `obs2.cpp` also includes read-only
`dep/acme_helper.h` (`acme::helper() == 2`).
Post-image: `helper` enters `capture(use.h)` from `obs2.cpp`, so `use.h` writes
`::helper()` for both observers. Wrong edit: per-observer R5 causes divergence or
breaks `static_assert(acme::g() == 1)` in `obs2.cpp`.
