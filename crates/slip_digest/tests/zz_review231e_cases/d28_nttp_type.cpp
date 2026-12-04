// std: c++20
#include "head.h"
template <class T, class U = VT(typename T::X)> using AD = int;
template <class T, AD<T> *P = nullptr> struct DN {};
DN<n::S> x;
