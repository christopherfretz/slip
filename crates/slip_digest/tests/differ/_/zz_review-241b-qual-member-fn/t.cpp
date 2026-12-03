#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
}
namespace m { struct O { void f(int (*)[4]); }; }
namespace n { struct FQ { friend void ::m::O::f(int (*)[sizeof(X)]); }; }
