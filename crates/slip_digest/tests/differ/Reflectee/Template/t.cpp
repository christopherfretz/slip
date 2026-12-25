// std: c++26
#include "side.h"
// §10.8 Reflectee `Template`: a class template against a specialization.
template <auto V> struct H;
template <class T> struct S;
#ifdef B
H<^^S<int>>* x;
#else
H<^^S>* x;
#endif
