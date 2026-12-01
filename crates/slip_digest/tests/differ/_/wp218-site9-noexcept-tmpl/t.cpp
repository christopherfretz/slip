#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q11, the site-9 drop at WP-3784): a non-dependent ADL call g(a, 1) in a late-parsed noexcept of a class template member; side B adds g(A, int), which clang binds.
namespace lib { struct A {}; void g(A, long) noexcept;
#ifdef B
void g(A, int) noexcept;
#endif
}
template <class T> struct C {
  lib::A a;
  T t;
  void f() noexcept(noexcept(g(a, 1)));
};
template struct C<int>;
