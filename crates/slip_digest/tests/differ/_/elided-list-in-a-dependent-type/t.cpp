#include "side.h"
// digest-kinds §4.4, the profile of a dependent expression (WP-802, Kiln WP-6087): `C{y}` whose element is the object itself, and `C(y)`, in the type of a parameter.
template <int N> struct A {};
struct C { constexpr C(int v) : x(v) {} constexpr C(const C &) = default; int x; };
#ifdef B
template <class T> void f(A<sizeof(T) + C(C{1}).x>);
#else
template <class T> void f(A<sizeof(T) + C{C{1}}.x>);
#endif
