// std: c++20
#include "side.h"
namespace N {
template<class T> concept C = sizeof(T) > 0;
template<class U> requires C<U> class X;
struct S {
#ifdef B
  template<class U> requires N::C<U> friend class N::X;
#else
  template<class U> requires C<U> friend class X;
#endif
};
}
