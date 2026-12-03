#include "side.h"
// WP-267 (WP-153 §8 `subst-<shape>-sugar`): the argument written `n::S`
// and written `N`: canonical arguments in the key, nothing of the use's
// spelling in the unit.
namespace n { struct S { static int s(); }; struct S2 { static int s(); }; }
template <class T, class = void> struct pm { static const int v = 0; };
template <class T> struct pm<T, decltype(void(T::s()))> { static const int v = 1; };
using N = n::S;
#ifdef B
int f() { return pm<N>::v; }
#else
int f() { return pm<n::S>::v; }
#endif
