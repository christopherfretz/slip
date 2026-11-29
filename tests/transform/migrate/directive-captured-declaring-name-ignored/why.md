09 §7 U1 (ii): a post-directive identifier token that is a declaring name
or a member name after `.` or `->` does not block pairing, even when `acme`
declares an entity of the same name in another file.
Pre-image: read-only `acme::val == 99` and `legacy::dep == 1`; owned `use.h` has
`using namespace legacy;` and `mine == 2`; `a.cpp` defines `struct Box { int val; }`
and reads `b.val`.
Post-image: `using namespace acme;` is safely paired in `use.h`, and `Box::val`
and `b.val` in `a.cpp` are untouched.
