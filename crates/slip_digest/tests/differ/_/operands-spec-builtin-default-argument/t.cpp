#include "side.h"
// WP-156 fix round 5 (WA-A, ruling 1b; the fifth review's b04): a default template
// argument's operand is built in for `legacy::E` (`SPEC_BUILTIN`) and the
// dependency's `acme::operator+<E>` once moved. The default argument's row is
// keyed by the template, so it is a site-9 entry of `D`'s operand unit, `builtin`
// on side A: the unit is on both sides and differs.
namespace acme { template <class T> int operator+(T, T); }
template <class T, int N = sizeof(T() + T())> struct D {};
#ifndef B
namespace legacy {
#else
namespace acme {
#endif
enum E { e0 };
D<E> d;
}
