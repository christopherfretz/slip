#include "side.h"
// WP-156 fix round 6 (ruling 1, option (b)): was a subject of
// `equal/_/limit-operands-array-bound`. The bound is a value only at the
// pin and a type name joins no expression, but `A<n::S>`'s own row of
// the dependent `T::s` (Kiln §18.9) is written whatever its slot:
// `n::S::s` on side A, `Base::s` on side B under the rename.
struct Base { using s = int; };
namespace n { struct S : Base {
#ifdef B
  using h = int;
#else
  using s = int;
#endif
}; }
template <class T> struct A { char a[sizeof(typename T::s)]; };
A<n::S> a;
