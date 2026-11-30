// std: c++20
#include "side.h"
// WP-211 (MF-C variant): two friends in one macro inside instantiated class template.
template<class T> concept C = sizeof(T) > 0;
#define TWO(q) template<class U> requires C<U> friend class q X; template<int v> requires (v > 0) friend struct q Y;
namespace N {
template<class U> requires C<U> class X;
template<int v> requires (v > 0) struct Y;
template<class V> struct S {
#ifdef B
  TWO(N::)
#else
  TWO()
#endif
};
S<int> s;
}
