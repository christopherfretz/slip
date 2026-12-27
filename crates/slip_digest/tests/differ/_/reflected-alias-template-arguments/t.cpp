// std: c++26
#include "side.h"
// §10.8 `Type.0`: one alias template with two arguments.
template <auto V> struct H;
template <class U> using A = int;
#ifdef B
H<^^A<long>>* x;
#else
H<^^A<int>>* x;
#endif
