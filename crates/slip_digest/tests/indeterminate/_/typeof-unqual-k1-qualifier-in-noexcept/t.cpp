#include "side.h"
// WP-106 fix round 3 (SF-C, y30, mutant Y30): K1 in the qualifier of a
// name in a noexcept expression.
using UQ = __typeof_unqual__(_Atomic int);
template <class V> struct W { static constexpr bool v = __is_same(V, int); };
void nx() noexcept(W<UQ>::v);
