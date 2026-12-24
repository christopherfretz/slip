# A miss that is counted in the image only

A right program whose satisfaction record has one unaccounted row more in the image than in the source.

- `pre.cpp` is the source, `post.cpp` the image: `legacy::E` moves to `acme::E`. `d.h` is the same file in both.
- Values: both programs return 50 with g++ 13, 14 and 16.1 and with clang 19, at C++20 and at C++23. The move changes nothing.
- What the record shows: the check of `C<legacy::E>` is satisfied, because `hit(t)` in its negated requirement finds no
  candidate. In the image the class is in `acme`, so argument-dependent lookup now has the candidate `acme::hit(const K<int>&)`
  of `d.h`; it is tried and rejected. The substitution of that attempt is the row without a place
  (`substitution/row-unresolved`).
- Slip therefore reads the check as undecided in the image and refuses the program.

Build: `g++-13 -std=c++20 pre.cpp -o pre && ./pre; echo $?`, and the same for `post.cpp`.
