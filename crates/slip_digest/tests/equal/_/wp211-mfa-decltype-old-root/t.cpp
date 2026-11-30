// std: c++20
#include "side.h"
// WP-211 (MF-A variant): old-root migration (N::X -> ::N::X) with decltype(K) and Arr<K>*.
template<int> struct Arr;
namespace N {
constexpr int K = 2;
template<class U, decltype(K) p, Arr<K> *a> struct X;
struct S {
#ifdef B
  template<class U, decltype(K) p, Arr<K> *a> friend struct ::N::X;
#else
  template<class U, decltype(K) p, Arr<K> *a> friend struct N::X;
#endif
};
}
