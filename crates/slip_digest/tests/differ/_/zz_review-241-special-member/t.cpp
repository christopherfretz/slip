#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
}
namespace m { struct O { O(int (*)[4]); }; }
namespace n { struct FS { friend ::m::O::O(int (*)[sizeof(X)]); }; }
