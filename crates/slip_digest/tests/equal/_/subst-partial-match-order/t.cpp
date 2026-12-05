#include "side.h"
// WP-267 (WP-153 §8 `subst-<shape>-order`): two matches with different
// arguments, in one order and in the other: a key's content does not
// depend on other keys.
namespace n { struct S { static int s(); }; struct S2 { static int s(); }; }
template <class T, class = void> struct pm { static const int v = 0; };
template <class T> struct pm<T, decltype(void(T::s()))> { static const int v = 1; };
#ifdef B
int g() { return pm<n::S2>::v; }
int f() { return pm<n::S>::v; }
#else
int f() { return pm<n::S>::v; }
int g() { return pm<n::S2>::v; }
#endif
