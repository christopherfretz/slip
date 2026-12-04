// std: c++20
#include "head.h"
template <class T, class U = VT(typename T::X)> using AD = int;
template <template <class...> class TT = AD> struct W { TT<n::S> v; };
W<> w;
