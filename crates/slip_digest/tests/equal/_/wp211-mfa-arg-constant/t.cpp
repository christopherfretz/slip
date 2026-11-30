// std: c++20
#include "side.h"
// WP-211 (MF-A, eq_ty3): expression template argument Arr<K>* in friend class template head.
template<int> struct Arr;
namespace N {
constexpr int K = 2;
template<class U, Arr<K> *p> struct X;
struct S {
#ifdef B
  template<class U, Arr<K> *p> friend struct N::X;
#else
  template<class U, Arr<K> *p> friend struct X;
#endif
};
}
