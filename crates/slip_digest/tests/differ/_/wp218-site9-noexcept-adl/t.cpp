#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q11, the site-9 drop at WP-3784): ADL call g(a, 1) in late-parsed noexcepts of a method and a constructor; side B adds g(A, int), which clang binds instead of g(A, long).
namespace lib { struct A {}; void g(A, long) noexcept;
#ifdef B
void g(A, int) noexcept;
#endif
}
struct C {
  lib::A a;
  void f() noexcept(noexcept(g(a, 1)));
  C() noexcept(noexcept(g(a, 1)));
};
