#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
struct FP { friend void pf(int (*)[sizeof(X)]); };
}
