#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
}
namespace m { struct O { void mf(int (*)[4]); }; }
namespace n { template <class T> struct FM { friend void ::m::O::mf(int (*)[sizeof(X)]); }; FM<int> fm; }
