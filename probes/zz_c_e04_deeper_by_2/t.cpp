// std: c++20
#include "side.h"
namespace N {
template<class U, template<class> class TT> struct X;
template<class A> struct S1 { template<class B2> struct S2 {
#ifdef B
  template<class U, template<class> class TT> friend struct N::X;
#else
  template<class U, template<class> class TT> friend struct X;
#endif
}; };
S1<int>::S2<long> s;
}
