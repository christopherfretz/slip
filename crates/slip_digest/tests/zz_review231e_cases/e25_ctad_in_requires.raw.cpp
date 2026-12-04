// std: c++20
#include "head.h"
template <class T> struct G3 { G3(T) {} };
template <class T, class = void_t<typename T::X>> using GA3 = G3<T>;
template <class U> requires requires { GA3{U{}}; } void f(U) {}
void k() { f(n::S{}); }
