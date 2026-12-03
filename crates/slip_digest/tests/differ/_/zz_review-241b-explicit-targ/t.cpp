#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T> void ftn(T) {}
struct FE { friend void ftn<int (*)[sizeof(X)]>(int (*)[sizeof(X)]); };
}
