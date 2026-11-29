// std: c++20
#include "side.h"
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;

namespace old { template<class U> requires C<U> class X; template<int v> requires (v > 0) struct Y; }
#define GRANT(q) template<class U> requires C<U> friend class q X; template<int v> requires (v > 0) friend struct q Y;
namespace nu {
struct S {
#ifdef B
  GRANT(::old::)
#else
  GRANT(old::)
#endif
};
}
