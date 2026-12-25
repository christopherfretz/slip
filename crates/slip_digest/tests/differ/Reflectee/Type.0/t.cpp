// std: c++26
#include "side.h"
// §10.8 Reflectee `Type.0`: an alias against the type it names: two reflections ([expr.reflect]).
template <auto V> struct H;
struct T;
using A = T;
#ifdef B
H<^^A>* x;
#else
H<^^T>* x;
#endif
