#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T> void ftn(T) {}
}
namespace m { struct FQ { friend void ::n::ftn<>(void (*)(int (*)[sizeof(X)])); }; }
