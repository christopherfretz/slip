09 §9.3, §19 MF6 (review 1 `s13_begin_ns_wrap`): an owned macro
`#define BEGIN_NS namespace legacy {` whose expansions all agree on renaming is
edited at its definition (tier 2), while a stayer (`Info<Mine>`) inside an
expanded block gets a full tier-0 wrap in the expanding file.
Pre-image: read-only `legacy::Info<T>`; owned `BEGIN_NS`/`END_NS` opening a block
with mover `Mine`, S1 stayer `Info<Mine>`, and mover `g()`.
Post-image: `BEGIN_NS` becomes `namespace acme {`, `Info<acme::Mine>` wrapped at
tier 0 in `a.cpp`, `g()` qualifies `legacy::Info<Mine>::v`.
