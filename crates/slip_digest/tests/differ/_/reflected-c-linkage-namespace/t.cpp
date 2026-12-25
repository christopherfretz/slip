// std: c++26
#include "side.h"
// §10.8: the one namespace that declares a reflected function with C language
// linkage. The function's key has no namespace.
namespace n { struct S; }
template <auto V> int q = 0;
#ifdef B
extern "C" void cf();
int f() { return q<^^cf>; }
#else
namespace n { extern "C" void cf(); }
int f() { return q<^^n::cf>; }
#endif
