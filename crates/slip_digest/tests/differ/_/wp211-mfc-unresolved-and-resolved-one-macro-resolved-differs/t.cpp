// std: c++20
#include "side.h"
// WP-211 (MF-C meaning change): unresolved friend beside resolved friend in one macro,
// resolved friend's concept changes C<V> -> E<V>.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
template<class T> concept E = sizeof(T) > 2;
template<class T> struct O { template<class U> requires D<U> struct In; };
#ifdef B
#define FF template<class U> requires D<U> friend struct O<V>::In; template<class U> requires E<V> friend class N::X;
#else
#define FF template<class U> requires D<U> friend struct O<V>::In; template<class U> requires C<V> friend class X;
#endif
namespace N {
template<class U> class X;
template<class V> struct S { FF };
}
