#include "head.h"
template <class T> struct D { template <class U, class = VT(typename U::X)> D(T, U) {} };
D d{1, n::S{}};
