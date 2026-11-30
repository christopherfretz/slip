// std: c++20
#include "side.h"
// Review of PR #61: dependent `__typeof_unqual__` that is the same on both
// sides, in instantiated positions (determinate and equal).
template <class T> struct Q { static constexpr int n = __is_same(__typeof_unqual__(T), int); static T t; using u = __typeof_unqual__(t); };
int z1 = Q<const int>::n;
Q<const int>::u z2;
