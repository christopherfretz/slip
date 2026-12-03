// std: c++20
#include "side.h"
// WP-238 (FD-1): non-dependent template-id friend inside a class template (FriendTarget::Type, !DEPENDENT).
namespace acme {
template <class U> constexpr int g(U x) { return x; }
template <class T> struct S {
#ifdef B
  friend constexpr int ::acme::g<>(int);
#else
  friend constexpr int g<>(int);
#endif
};
}
