#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q11, the site-9 drop at WP-3784): ADL call g(c.a, 1) in the late-parsed noexcept of a friend defined in class; side B adds g(A, int), which clang binds.
namespace lib { struct A {}; void g(A, long) noexcept;
#ifdef B
void g(A, int) noexcept;
#endif
}
struct C {
  lib::A a;
  friend void h(C c) noexcept(noexcept(g(c.a, 1))) {}
};
