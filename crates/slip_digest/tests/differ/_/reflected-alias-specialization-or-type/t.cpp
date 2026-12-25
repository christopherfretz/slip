// std: c++26
#include "side.h"
// §10.8 `Type.0`: a specialization of an alias template and the type it is.
template <auto V> struct H;
template <class U> using A = int;
#ifdef B
H<^^A<int>>* x;
#else
H<^^int>* x;
#endif
