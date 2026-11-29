#include "side.h"
// WP-106 fix round 3 (SF-C, y44, mutants Y30 and Y44): K1 in the qualifier
// of a name in an array bound.
using UQ = __typeof_unqual__(_Atomic int);
template <class V> struct W { static constexpr bool v = __is_same(V, int); };
int a[W<UQ>::v ? 2 : 1];
