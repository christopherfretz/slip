// std: c++20
#include "head.h"
template <class T, class U = void_t<typename T::X>> using AD = int;
template <class V> struct Bx {};
template <class T> struct D : Bx<AD<T>> {};
D<n::S> d;
