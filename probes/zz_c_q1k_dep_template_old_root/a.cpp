#include "dep.h"
namespace acme { int x() { return 0; } }
namespace legacy { D<int> d; int u() { return df(d) + acme::x(); } }
