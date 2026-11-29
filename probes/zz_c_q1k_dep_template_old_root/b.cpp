#include "dep.h"
namespace acme { int x() { return 0; } }
namespace acme { legacy::D<int> d; int u() { return df(d) + acme::x(); } }
