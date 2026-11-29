// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

#define FR(h, n) h friend class n;
namespace N {
template<class U> class X;
template<class V> struct S {
#ifdef B
  FR(template<class U> requires D<V>, N::X)
#else
  FR(template<class U> requires C<V>, N::X)
#endif
};
}
