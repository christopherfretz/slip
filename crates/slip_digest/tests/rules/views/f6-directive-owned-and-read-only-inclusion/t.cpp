#include "side.h"
#include "new_dep.h"
#ifdef B
namespace acme { int g(int); }
#else
namespace legacy { int g(int); }
#endif
#include "ro_inc.h"
#include "own.h"
int u() { return g(1); }
