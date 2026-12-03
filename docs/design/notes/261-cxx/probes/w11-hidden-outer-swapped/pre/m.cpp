#include "d.h"
namespace legacy __attribute__((visibility("hidden"))) { namespace in { int mine() { return 1; } } }
namespace legacy { namespace in { int other() { return 2; } } }
int u() { return legacy::in::mine() + legacy::in::other(); }
