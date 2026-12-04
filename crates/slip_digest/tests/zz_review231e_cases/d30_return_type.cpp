// std: c++20
#include "head.h"
template <class T, class U = VT(typename T::X)> using AD = int;
template <class T> AD<T> f() { return 0; }
int u = f<n::S>();
