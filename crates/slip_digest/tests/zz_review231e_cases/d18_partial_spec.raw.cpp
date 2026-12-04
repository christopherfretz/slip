// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
template <class T, class = int> struct P { static const int v = 0; };
template <class T> struct P<T, AD<T>> { static const int v = 1; };
int u = P<n::S>::v;
