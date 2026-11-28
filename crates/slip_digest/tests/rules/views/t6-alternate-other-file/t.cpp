#include "side.h"
#include "new_dep.h"
#ifdef B
namespace acme { int g(int); }
#else
namespace legacy { int g(int); }
#endif
#include "x.h"
#include "y.h"
int u() { return g(1); }
