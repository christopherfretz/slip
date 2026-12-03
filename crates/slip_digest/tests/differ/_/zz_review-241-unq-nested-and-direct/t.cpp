#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T, class U> void f2(T, U) {}
struct FU { friend void f2<>(void (*)(int (*)[sizeof(X)]), int (*)[sizeof(X)]); };
}
