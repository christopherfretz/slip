// std: c++20
#include "side.h"
// WP-211 (MF-A, eq_q2v5): decltype(K) in friend class template head inside
// instantiated class template (target N::X spells `const int p`, friend spells
// `decltype(K) p`, pinning the `!made_by_instantiation` guard in `friend_form`).
namespace N {
constexpr int K = 2;
template<class U, const int p> struct X;
template<class V> struct S {
#ifdef B
  template<class U, decltype(K) p> friend struct N::X;
#else
  template<class U, decltype(K) p> friend struct X;
#endif
};
S<int> s;
}
