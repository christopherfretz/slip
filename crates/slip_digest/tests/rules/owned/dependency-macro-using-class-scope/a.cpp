#include "dep.h"
namespace legacy { struct B { int f(int); }; struct D : B { USE_F() int f(long); }; }
int use(legacy::D &d) { return d.f(1); }
