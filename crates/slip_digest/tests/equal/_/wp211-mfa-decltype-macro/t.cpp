// std: c++20
#include "side.h"
// WP-211 (MF-A variant): decltype(K) and Arr<K>* in friend head through a macro.
template<int> struct Arr;
#define FR(q) template<class U, decltype(K) p, Arr<K> *a> friend struct q X;
namespace N {
constexpr int K = 2;
template<class U, decltype(K) p, Arr<K> *a> struct X;
struct S {
#ifdef B
  FR(N::)
#else
  FR()
#endif
};
}
