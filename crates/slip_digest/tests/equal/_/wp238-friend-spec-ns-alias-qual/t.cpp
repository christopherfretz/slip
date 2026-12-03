// std: c++20
#include "side.h"
// WP-238 (FD-1): namespace alias qualifier on dependent template-id friend is spelling.
namespace acme {
template <class U> constexpr int g(U u) { return u.p; }
}
namespace alias = acme;
namespace acme {
template <class T> struct S {
#ifdef B
  friend constexpr int alias::g<>(S);
#else
  friend constexpr int g<>(S);
#endif
private:
  int p = 1;
};
}
static_assert(acme::g(acme::S<int>{}) == 1);
