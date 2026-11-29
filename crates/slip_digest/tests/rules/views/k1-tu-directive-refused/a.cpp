#include "new_dep.h"
namespace legacy { int g(int); }
using namespace legacy;
using namespace acme;
int u() { return g(1); }
_BitInt(8 + __is_same(__typeof_unqual__(_Atomic int), int)) w;
