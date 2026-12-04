#include "../head.h"
template <class T> int f(T) noexcept(sizeof(VT(typename T::X) *) > 0) { return 0; }
int u = f(n::S{});
