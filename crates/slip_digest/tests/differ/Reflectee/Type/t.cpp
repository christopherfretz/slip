// std: c++26
#include "side.h"
// §10.8 Reflectee `Type`: a type against a variable.
template <auto V> struct H;
struct T;
extern int v;
#ifdef B
H<^^v>* x;
#else
H<^^T>* x;
#endif
