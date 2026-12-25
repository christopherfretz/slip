// std: c++26
#include "side.h"
// §10.8 Reflectee `Decl.0`: two variables of one type.
template <auto V> struct H;
extern int v, u;
#ifdef B
H<^^u>* x;
#else
H<^^v>* x;
#endif
