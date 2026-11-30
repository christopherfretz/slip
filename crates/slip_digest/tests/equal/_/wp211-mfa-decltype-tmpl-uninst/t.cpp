// std: c++20
#include "side.h"
// WP-211 (MF-A, eq_q2v4): decltype(K) in friend class template head inside uninstantiated class template.
namespace N {
constexpr int K = 2;
template<class U, decltype(K) p> struct X;
template<class V> struct S {
#ifdef B
  template<class U, decltype(K) p> friend struct N::X;
#else
  template<class U, decltype(K) p> friend struct X;
#endif
};
}
