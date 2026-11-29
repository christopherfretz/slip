// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace M { template<class T> concept C = sizeof(T) > 0; }
namespace N {
template<class U> requires C<U> class X;
struct S {
#ifdef B
  template<class U> requires M::C<U> friend class N::X;
#else
  template<class U> requires C<U> friend class X;
#endif
};
}
