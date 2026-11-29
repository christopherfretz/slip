// std: c++20
#include "side.h"
// WP-126 FR3 variant (the migration case): friends of the old root's templates declared
// in the new namespace, requalified to `::old`.
namespace old {
template<class T> concept C = sizeof(T) > 0;
template<class U> requires C<U> class X;
template<int v> requires (v > 0) class Y;
}
namespace nu {
using namespace old;
struct S {
#ifdef B
  template<class U> requires ::old::C<U> friend class ::old::X;
  template<int v> requires (v > 0) friend class ::old::Y;
#else
  template<class U> requires old::C<U> friend class old::X;
  template<int v> requires (v > 0) friend class old::Y;
#endif
};
}
