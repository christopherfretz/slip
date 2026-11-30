// std: c++20
#include "side.h"
// WP-211 (MF-A meaning change): Arr<K>* vs Arr<L>* (same value) in friend head.
template<int> struct Arr;
namespace N {
constexpr int K = 2;
constexpr int L = 2;
template<class U, Arr<2> *p> struct X;
struct S {
#ifdef B
  template<class U, Arr<L> *p> friend struct N::X;
#else
  template<class U, Arr<K> *p> friend struct X;
#endif
};
}
