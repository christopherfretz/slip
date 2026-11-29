// std: c++20
#include "side.h"
// WP-126 FR3 variant: a non-type parameter of an alias declared in the old namespace.
namespace old { using I = int; }
namespace N {
template<old::I v> class X;
struct S {
#ifdef B
  template<::old::I v> friend class ::N::X;
#else
  template<old::I v> friend class X;
#endif
};
}
