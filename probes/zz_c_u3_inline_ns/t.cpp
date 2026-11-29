// std: c++20
#include "side.h"
namespace N {
inline namespace v1 { template<class U, template<class> class TT> struct X; }
template<class V> struct S {
#ifdef B
  template<class U, template<class> class TT> friend struct v1::X;
#else
  template<class U, template<class> class TT> friend struct X;
#endif
};
S<int> s;
}
