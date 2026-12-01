#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q11, the site-9 drop at WP-3784): member call m.swap(m, 1) in late-parsed noexcepts of a method and a destructor; side B adds swap(M &, int), which clang binds.
struct M {
  void swap(M &, long) noexcept;
#ifdef B
  void swap(M &, int) noexcept;
#endif
};
struct C {
  M m;
  void f() noexcept(noexcept(m.swap(m, 1)));
  ~C() noexcept(noexcept(m.swap(m, 1)));
};
