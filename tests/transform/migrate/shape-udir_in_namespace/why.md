09 §15.1 MF8, §7 U1 (`unpaired`), §6.2 R4 (review 2 `udir_in_namespace`): a
using-directive inside `namespace M` affects later blocks of `M` in other files
(`a.cpp`) and qualified lookups `M::Foo` in read-only files (`dep/k.h`); since
`Foo` is declared in `acme` outside `m_use.h`, pairing is unsafe (`unpaired`).
Pre-image: `m_use.h` has `namespace M { using namespace legacy; ... mover(); }`;
`dep/k.h` uses `M::Foo`; `a.cpp` reopens `namespace M` using `Foo`.
Post-image: no `using namespace acme;` is inserted; `mover()` in `m_use.h` is
qualified `acme::mover()` (R4); `a.cpp` and `dep/k.h` are unchanged. Wrong edit
(shape's naive `POST`): pairing `using namespace acme;` makes `Foo` and `M::Foo`
ambiguous and fails to compile.
