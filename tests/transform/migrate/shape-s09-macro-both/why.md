09 §6.2 R12, §9.2 item 5, §9.3, §20 (review 1 `s09_macro_both`; WP-178 ruling 5):
`#define QUAL(x) legacy::x` splits qualifier (body) and identifier (argument), so
it is `crossing` at each expansion needing an edit, with no tier-2 vote.
Pre-image: owned `qual.h` defining `QUAL(x)`; read-only `dep/dep.h` expanding
`QUAL(dep)` (`dep` stays, S1); owned `a.cpp` expanding `QUAL(mine)` (`mine` moves).
Expected refusal: `refuse(crossing)` at `a.cpp:6:37` pinning `legacy::mine`;
nothing for `QUAL(dep)`. Wrong edit: rewriting `legacy::` in `qual.h` breaks `ro_user()`.
