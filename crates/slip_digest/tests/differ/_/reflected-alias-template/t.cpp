// std: c++26
#include "side.h"
// §10.8 `Type.0`: two alias templates with one argument and one type.
template <auto V> struct H;
template <class U> using A = int;
template <class U> using C = int;
#ifdef B
H<^^C<int>>* x;
#else
H<^^A<int>>* x;
#endif
