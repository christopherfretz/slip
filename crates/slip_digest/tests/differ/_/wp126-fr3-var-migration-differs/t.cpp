// std: c++20
#include "side.h"
// WP-126 FR3 variant negative (the migration case): the new namespace's concept of the same
// definition in place of the old root's.
namespace old {
template<class T> concept C = sizeof(T) > 0;
template<class U> requires C<U> class X;
}
namespace nu {
template<class T> concept C = sizeof(T) > 0;
struct S {
#ifdef B
  template<class U> requires nu::C<U> friend class ::old::X;
#else
  template<class U> requires old::C<U> friend class ::old::X;
#endif
};
}
