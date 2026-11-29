// std: c++20
#include "side.h"
#define FR(K) template<class P, template<class Q, K> class TT> friend struct N::X;
namespace N {
template<class P, template<class Q, P> class TT> struct X;
template<class V> struct S {
#ifdef B
  FR(Q)
#else
  FR(P)
#endif
};
S<int> s;
}
