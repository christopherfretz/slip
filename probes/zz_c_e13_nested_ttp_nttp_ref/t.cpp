// std: c++20
#include "side.h"
namespace N {
template<class P, template<class Q, P> class TT> struct X;
template<class V> struct S {
#ifdef B
  template<class P, template<class Q, P> class TT> friend struct N::X;
#else
  template<class P, template<class Q, P> class TT> friend struct X;
#endif
};
S<int> s;
}
