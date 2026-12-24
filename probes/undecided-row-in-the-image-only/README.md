# A miss that is counted in the image only

A right program whose satisfaction record has one unaccounted row more in the image than in the source.

- `pre.cpp` is the source, `post.cpp` the image: `legacy::E` moves to `acme::E`. `d.h` is the same file in both.
- Values: both programs return 50 with g++ 13, 14 and 16.1 and with clang 19, at C++20 and at C++23. The move changes nothing.
- What the record shows (`-fclang-compat=22 -fkiln-dump-written-refs`, Kiln 69eb598d4f): the check `C<legacy::E>` of the source
  has `rows=1 unaccounted=0 cert=1`; the check `C<acme::E>` of the image has `rows=1 unaccounted=1 cert=0`, and `hit` has the route
  `adl-ns(acme -> acme::hit)`. In the image argument-dependent lookup finds `acme::hit(const K<int>&)` of `d.h`; in the source it
  finds nothing. The miss has no place in the record.
- Slip therefore reads the check as undecided in the image and refuses the program.

Build: `g++-13 -std=c++20 pre.cpp -o pre && ./pre; echo $?`, and the same for `post.cpp`.
