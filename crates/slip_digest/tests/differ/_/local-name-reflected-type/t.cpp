// std: c++26
#include "side.h"
// digest §4.3 "Names a program reads": a program can read the name of a
// reflected local class (`identifier_of`), as a constant or in the expression.
template <auto V> int q = 0;
#ifdef B
int f() { struct Y {}; return q<^^Y>; }
#else
int f() { struct X {}; return q<^^X>; }
#endif
