09 §4 S4 (b), §6.2 R1, §11.3, §20 (WP-178 ruling 1): owned `legacy::hook<T>` is
held in `legacy` by S4 (b) via `dep::call(legacy::Dep{6})`, so it cannot follow
moving owned `legacy::Mine` in `dep::call(legacy::Mine{8})`.
Pre-image: read-only `legacy::Dep` and `dep::call<T>`; owned `legacy::Mine` and
`legacy::hook<T>`; instantiations with both `Dep` and `Mine`.
Expected refusal: `refuse(not_owned)` at `dep/dep.h:10:10` pinning
`legacy::Mine` (`hook` is held by S4 (b), so §11.3 pins the moving argument).
Wrong edit: moving `Mine` to `acme` breaks `dep::call(acme::Mine{8})`.
