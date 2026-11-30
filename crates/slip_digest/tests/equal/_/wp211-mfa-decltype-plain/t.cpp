// std: c++20
#include "side.h"
// WP-211 (MF-A, eq_q2v3): non-dependent decltype(K) in friend class template head, plain class.
namespace N {
constexpr int K = 2;
template<class U, decltype(K) p> struct X;
struct S {
#ifdef B
  template<class U, decltype(K) p> friend struct N::X;
#else
  template<class U, decltype(K) p> friend struct X;
#endif
};
}
