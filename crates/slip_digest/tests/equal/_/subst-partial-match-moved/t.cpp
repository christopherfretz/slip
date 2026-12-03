#include "side.h"
// WP-267 (WP-153 §8 `subst-<shape>-moved`): an unrelated declaration after
// the pattern and before it, blank lines added: no position in the unit.
#ifdef B
int unrelated;


#endif
namespace n { struct S { static int s(); }; struct S2 { static int s(); }; }
template <class T, class = void> struct pm { static const int v = 0; };
template <class T> struct pm<T, decltype(void(T::s()))> { static const int v = 1; };
#ifndef B
int unrelated;
#endif
int f() { return pm<n::S>::v; }
