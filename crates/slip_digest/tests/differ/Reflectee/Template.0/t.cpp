// std: c++26
#include "side.h"
// §10.8 Reflectee `Template.0`: two class templates.
template <auto V> struct H;
template <class T> struct S;
template <class T> struct R;
#ifdef B
H<^^R>* x;
#else
H<^^S>* x;
#endif
