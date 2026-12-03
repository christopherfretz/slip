#include "dep.h"
namespace acme { int mine() { return 1; } }
namespace acme __attribute__((visibility("hidden"))) { int other() { return 2; } }
int u() { return acme::mine() + acme::other(); }
