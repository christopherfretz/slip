09 §7 U4 (`friend_first_declaration`), §11.2: an unqualified friend function
declaration that is the first declaration in `obs1.cpp` but redeclares a staying
entity (`dep/dep.h`, S1) in `obs2.cpp` cannot be qualified in `obs1.cpp` and
cannot be left unqualified in `obs2.cpp` because `legacy::probe` accesses private
`Box::secret`.
Pre-image: `obs1.cpp` includes only `box.h`; `obs2.cpp` includes `dep/dep.h` and
`box.h` and defines `legacy::probe(int)` reading `Box::secret`.
Expected refusal: `refuse(friend_first_declaration)` at `box.h:5:3` pinning
`legacy::Box`. Wrong edits: qualifying fails `obs1.cpp`; leaving unqualified
fails access to `acme::Box::secret` in `obs2.cpp`.
