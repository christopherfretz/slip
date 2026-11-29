09 §6.2 R5, §1.2 X4: `capture(F)` is folded only over observers that read
`F`; an unrelated observer declaring `acme::helper` must not capture `helper` in
`a.cpp`.
Pre-image: `a.cpp` calls global `helper() == 1` inside `legacy::g()` and never
includes `dep/acme_helper.h`; unrelated `b.cpp` includes `dep/acme_helper.h`.
Post-image: `a.cpp` renames `legacy` to `acme` and keeps `helper()` unqualified
(R2(b)). Wrong edit: folding R5 over all observers over-qualifies `::helper()`.
