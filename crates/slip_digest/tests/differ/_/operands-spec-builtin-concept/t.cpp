#include "side.h"
// WP-156 fix round 5 (WA-A, ruling 1b; the fifth review's b05): a concept's operand
// is built in for `legacy::E` and the dependency's `acme::operator+<E>` once moved;
// the concept's row is a site-9 entry of `Add`'s operand unit, `builtin` on side A.
namespace acme { template <class T> int operator+(T, T); }
template <class T> concept Add = sizeof(T() + T()) == sizeof(int);
#ifndef B
namespace legacy {
#else
namespace acme {
#endif
enum E { e0 };
static_assert(Add<E>);
}
