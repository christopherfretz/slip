09 §4 S1, §3.3 item 1, §5.1 M4, §6.2 R4: an entity declared in a read-only file
in one observer stays in every observer, including observers that only see an
owned forward declaration.
Pre-image: `obs1.cpp` includes only `fwd.h` (forward-declaring `DepClass`);
`obs2.cpp` includes both `dep/dep.h` (defining `DepClass`) and `fwd.h`.
Post-image: the ownership fold marks `legacy::DepClass` S1 everywhere; `fwd.h`
keeps `struct DepClass;` in `legacy` (M4) and moves `OwnedClass` to `acme` with
`legacy::DepClass *p`. Wrong edit: moving `DepClass` in `fwd.h` breaks
`Same<decltype(acme::OwnedClass::p), legacy::DepClass *>` in `obs2.cpp`.
