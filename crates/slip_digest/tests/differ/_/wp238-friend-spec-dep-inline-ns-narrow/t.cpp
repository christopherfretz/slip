// std: c++20
#include "side.h"
// WP-238 (FD-1): ::N::g<> (found = {N::g, N::I::g}) differs from ::N::I::g<> (found = {N::I::g}).
namespace N {
template <class U> requires true constexpr int g(U u) { return u.p; }
inline namespace I {
template <class U> constexpr int g(U u) { return u.p + 1; }
}
template <class T> struct S {
#ifdef B
  friend constexpr int ::N::I::g<>(S);
#else
  friend constexpr int ::N::g<>(S);
#endif
private:
  int p = 1;
};
}
