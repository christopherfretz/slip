#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
struct O { void mf(int (*)[4]); };
struct FM { friend void O::mf(int (*)[sizeof(X)]); };
}
