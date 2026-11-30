// std: c++20
#include "side.h"
// WP-211 (MF-A operands pin): decltype(K) and Arr<K>* in a friend class template head
// produce one operand group on N::X and one on N::S::<friend N::X> on both sides
// (never duplicating the friend redeclaration's group onto N::X on side A).
template<int> struct Arr;
namespace N {
constexpr int K = 2;
template<class U, decltype(K) p, Arr<K> *a> struct X;
struct S {
#ifdef B
  template<class U, decltype(K) p, Arr<K> *a> friend struct N::X;
#else
  template<class U, decltype(K) p, Arr<K> *a> friend struct X;
#endif
};
}
