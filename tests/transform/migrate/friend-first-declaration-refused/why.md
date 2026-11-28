09 §7 U4 (`friend_first_declaration`): an unqualified friend function
declaration that is the first declaration in `obs1.cpp` but redeclares a staying
entity (`dep/dep.h`) in `obs2.cpp` cannot be qualified in `obs1.cpp` (ill-formed).
Pre-image: `obs1.cpp` includes only `box.h` (`friend constexpr int probe(int);`
is first declaration); `obs2.cpp` includes `dep/dep.h` (`legacy::probe`, S1) then `box.h`.
Expected refusal: `refuse(friend_first_declaration)` at `box.h:5:24` pinning
`legacy::Box`. Wrong edit: qualifying `legacy::probe` fails to compile `obs1.cpp`.
