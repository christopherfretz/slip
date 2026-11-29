// std: c++20
#include "side.h"
// WP-126 FR3 variant: a friend declared in the old root, requalified to `::old`.
namespace old {
template<class T> concept C = sizeof(T) > 0;
template<class U> requires C<U> class X;
struct S {
#ifdef B
  template<class U> requires ::old::C<U> friend class ::old::X;
#else
  template<class U> requires C<U> friend class X;
#endif
};
}
