// std: c++20
#include "side.h"
// WP-211 (MF-A meaning change): decltype(K) vs decltype(L) (same value) in friend head.
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<class U, const int p> struct X;
struct S {
#ifdef B
  template<class U, decltype(L) p> friend struct N::X;
#else
  template<class U, decltype(K) p> friend struct X;
#endif
};
}
