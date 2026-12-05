// std: c++20
#include "side.h"
// WP-238 (FD-1): inline namespace qualifier spellings finding the same template are equal.
// (S2 lives inside I so I encloses S2; S3 uses an int parameter to avoid Kiln WP-4018
// when ::acme::I:: does not enclose acme::S3.)
namespace acme {
inline namespace I {
template <class U> constexpr int g(U u) { return u.p; }
template <class U> constexpr int h(U x) { return x; }
template <class T> struct S2 {
#ifdef B
  friend constexpr int ::acme::I::g<>(S2);
#else
  friend constexpr int ::acme::g<>(S2);
#endif
private:
  int p = 2;
};
}
template <class T> struct S1 {
#ifdef B
  friend constexpr int ::acme::g<>(S1);
#else
  friend constexpr int g<>(S1);
#endif
private:
  int p = 1;
};
template <class T> struct S3 {
#ifdef B
  friend constexpr int ::acme::I::h<>(int);
#else
  friend constexpr int ::acme::h<>(int);
#endif
};
}
static_assert(acme::g(acme::S1<int>{}) == 1 && acme::g(acme::S2<int>{}) == 2);
