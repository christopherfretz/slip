#include "../head.h"
template <class T> int f(T, int = sizeof(VT(typename T::X) *)) { return 0; }
int u = f(n::S{});
