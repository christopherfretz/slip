#include "side.h"
// WP-267 (WP-153 §8 `subst-<shape>-sugar-operand`): the match's first use is
// written `n::S` on one side and `decltype(make())` on the other (the two
// functions swap places): the walk of the root stops at a substituted
// parameter, so nothing of the first use's spelling is in the unit. (As WP-153
// wrote it, one function changing its spelling, the pair is not equal since
// WP-156: `decltype(make())` gives that function an operand unit.)
namespace n { struct S { static int s(); }; struct S2 { static int s(); }; }
template <class T, class = void> struct pm { static const int v = 0; };
template <class T> struct pm<T, decltype(void(T::s()))> { static const int v = 1; };
n::S make();
#ifdef B
int g() { return pm<decltype(make())>::v; }
int f() { return pm<n::S>::v; }
#else
int f() { return pm<n::S>::v; }
int g() { return pm<decltype(make())>::v; }
#endif
