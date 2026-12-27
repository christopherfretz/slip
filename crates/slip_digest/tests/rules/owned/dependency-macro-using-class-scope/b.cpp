#include "dep.h"
namespace acme { struct B { int f(int); }; struct D : B { USE_F() int f(long); }; }
int use(acme::D &d) { return d.f(1); }
