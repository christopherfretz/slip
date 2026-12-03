#include "d.h"
namespace acme { namespace in { int mine() { return 1; } } }
namespace acme __attribute__((visibility("hidden"))) { namespace in { int other() { return 2; } } }
int u() { return acme::in::mine() + acme::in::other(); }
