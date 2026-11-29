// std: c++20
#include "side.h"
// WP-126 FR3 (MF1, probe o2b): as `-requires-concept`, with a constrained parameter `template<C U>`.
template<class T> concept C = sizeof(T) == 4;
namespace N {
template<C U> class X;
struct S {
#ifdef B
  template<C U> friend class N::X;
#else
  template<C U> friend class X;
#endif
};
}
