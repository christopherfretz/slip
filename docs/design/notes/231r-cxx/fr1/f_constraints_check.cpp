#include "../head.h"
template <class T> requires (sizeof(VT(typename T::X) *) > 0) constexpr int f(T) { return 1; }
constexpr int f(...) { return 2; }
int u = f(n::S{});
