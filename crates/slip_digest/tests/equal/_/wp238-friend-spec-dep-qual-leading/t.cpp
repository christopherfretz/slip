// std: c++20
#include "side.h"
// WP-238 (FD-1): dependent template-id friend equal with vs without leading ::acme::.
namespace acme {
template <class U> constexpr int g(U u) { return u.p; }
template <class T> struct S {
#ifdef B
  friend constexpr int ::acme::g<>(S);
#else
  friend constexpr int g<>(S);
#endif
private:
  int p = 1;
};
}
static_assert(acme::g(acme::S<int>{}) == 1);
