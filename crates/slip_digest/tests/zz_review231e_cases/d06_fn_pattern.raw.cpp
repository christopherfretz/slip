// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
template <class T> int f() { AD<T> v = 0; return v; }
int u = f<n::S>();
