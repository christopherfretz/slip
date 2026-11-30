#include "h.h"
namespace acme { int g() { return 1; } static int s() { return 2; } }
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::s() + acme::t() + modern::z(); }
