// std: c++20
#include "side.h"
// WP-238 (FD-1): GLOBAL :: qualifier on template-id friend is spelling (dependent and non-dependent).
template <class U> constexpr int g(U u) { return u.p; }
template <class T> struct S {
#ifdef B
  friend constexpr int ::g<>(S);
#else
  friend constexpr int g<>(S);
#endif
private:
  int p = 1;
};
struct C {
#ifdef B
  friend constexpr int ::g<>(C);
#else
  friend constexpr int g<>(C);
#endif
private:
  int p = 2;
};
static_assert(g(S<int>{}) == 1 && g(C{}) == 2);
