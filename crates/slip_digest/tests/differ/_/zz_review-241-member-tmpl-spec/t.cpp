#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
}
namespace m { struct O { template <class T> void mt(T); }; }
namespace n { struct FM { friend void ::m::O::mt<>(int (*)[sizeof(X)]); }; }
