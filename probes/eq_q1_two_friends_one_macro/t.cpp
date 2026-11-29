// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

namespace N {
template<class U> requires C<U> class X;
template<int v> requires (v > 0) struct Y;
#ifdef B
#define TWO template<class U> requires C<U> friend class N::X; template<int v> requires (v > 0) friend struct N::Y;
#else
#define TWO template<class U> requires C<U> friend class X; template<int v> requires (v > 0) friend struct Y;
#endif
struct S { TWO };
}
