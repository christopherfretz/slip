// std: c++20
#include "side.h"
// WP-126 FR3 variant negative: another template, whose parameter has another type.
namespace old { using I = int; using L = long; }
namespace N {
template<old::I v> class X;
template<old::L v> class Y;
struct S {
#ifdef B
  template<old::L v> friend class N::Y;
#else
  template<old::I v> friend class N::X;
#endif
};
}
