// std: c++26
#include "side.h"
// WP-156 fix round 6: the control of `operands-pack-index-type-name`. A
// type name in a pack index that does not depend on the template is
// spelled in the pattern, which keeps the index as written: the pattern
// `P::f` changes (`n::S::Y` on side A, `Base::Y` on side B under the
// rename). So no pack index is a named limit.
struct Base { struct Y { int a; }; };
namespace n { struct S : Base {
#ifdef B
  struct Z { int a; };
#else
  struct Y { int a; };
#endif
}; }
template <class S, class... T> struct P { T...[sizeof(n::S::Y) - 4] f; };
P<int, n::S, long> p;
