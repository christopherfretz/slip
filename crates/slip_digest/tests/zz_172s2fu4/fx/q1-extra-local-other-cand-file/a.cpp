#include "h.h"
namespace legacy { int g() { return 1; } }
namespace acme { static int s() { return 2; } int z() { return 3; } }
int u() { return legacy::g() + acme::s() + acme::t() + acme::z(); }
