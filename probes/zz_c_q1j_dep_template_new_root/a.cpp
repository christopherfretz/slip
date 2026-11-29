#include "dep.h"
namespace acme { int x() { return 0; } }
namespace legacy { acme::D<int> d; int u() { return df(d) + acme::x(); } }
