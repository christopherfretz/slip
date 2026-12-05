#include "side.h"
// WP-156 fix round 7 (the sixth review's WA-1): a dependent name in a
// template-head or in a deduction guide's explicit-specifier has no
// specialisation's row (Kiln §18.9) until Kiln WP-3743; renaming `n::S::X`
// makes it find `Base::X`. Kiln records the rows now, so the change is
// seen; a substitution Kiln cannot place is a miss (WP-231).
// An alias template, which has no instances: its own operand unit.
struct Base { struct X { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class T, class U> concept C = sizeof(U) > 0;
template <int...> struct W {};
template <class T, C<typename T::X> auto V> using AT = W<V>;
AT<n::S, 1> at;
