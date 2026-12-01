#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q6/Q11, site 9): a non-dependent member call m.swap(m, 1) (m is not dependent) in a late-parsed noexcept of a class template member; side B adds swap(M &, int), which clang binds.
struct M {
  void swap(M &, long) noexcept;
#ifdef B
  void swap(M &, int) noexcept;
#endif
};
template <class T> struct C {
  M m;
  void f() noexcept(noexcept(m.swap(m, 1)));
};
template struct C<int>;
