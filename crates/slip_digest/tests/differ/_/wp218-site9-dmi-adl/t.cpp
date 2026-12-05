#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q11, the site-9 drop at WP-3784): control: ADL call g(a, 1) in a default member initializer; side B adds g(A, int), which clang binds.
namespace lib { struct A {}; constexpr int g(A, long) { return 1; }
#ifdef B
constexpr int g(A, int) { return 1; }
#endif
}
struct C {
  lib::A a;
  int x = g(a, 1);
};
