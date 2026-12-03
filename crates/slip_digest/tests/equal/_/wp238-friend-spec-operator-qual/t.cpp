// std: c++20
#include "side.h"
// WP-238 (FD-1): operator template-id friend equal with vs without ::acme::.
namespace acme {
template <class T> constexpr int operator==(T a, T b) { return a.p + b.p; }
template <class T> struct S {
#ifdef B
  friend constexpr int ::acme::operator==<>(S, S);
#else
  friend constexpr int operator==<>(S, S);
#endif
private:
  int p = 1;
};
}
static_assert((acme::S<int>{} == acme::S<int>{}) == 2);
