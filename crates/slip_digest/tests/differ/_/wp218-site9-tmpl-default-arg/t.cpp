#include "side.h"
// std: c++20
// WP-218 review (probe landed in fix round 1) (Q6/Q11, site 9): a non-dependent ADL call in a late-parsed default argument of a class template member; side B adds g(A, int), which clang binds.
namespace lib { struct A {}; constexpr int g(A, long) { return 1; }
#ifdef B
constexpr int g(A, int) { return 1; }
#endif
}
template <class T> struct C {
  void f(int x = g(lib::A{}, 1));
};
template struct C<int>;
