09 §2 (two views), §5.1 M1, §6.2 R2/R3/R4, §17.4 (`M4-R1a`): a nested namespace
splits cleanly into two views across files: read-only `legacy::sub::Dep` and
`dep_val(int)` stay while owned `legacy::sub::Mine` and `combine` move to
`acme::sub`.
Pre-image: `dep/dep.h` declares `legacy::sub::Dep` and non-ADL `dep_val(int)`;
`mine.h` defines `Mine` and `combine`; `a.cpp` and `b.cpp` use both views.
Post-image: `mine.h` moves to `acme::sub` with `legacy::sub::Dep` and
`legacy::sub::dep_val(d.v)` (R4, ordinary lookup); `a.cpp` and `b.cpp` keep
`legacy::sub::Dep` (R2(a)) and respell `Mine`/`combine` (R3).
Wrong edit: respelling `Dep` to `acme::sub::Dep` or leaving `dep_val(d.v)` unqualified fails to compile.
