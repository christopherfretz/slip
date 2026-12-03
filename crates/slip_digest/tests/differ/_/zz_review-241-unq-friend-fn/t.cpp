#include "side.h"
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
void g(int (*)[4]);
struct FG { friend void g(int (*)[sizeof(X)]); };
}
