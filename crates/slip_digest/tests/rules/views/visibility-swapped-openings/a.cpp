#include "dep.h"
namespace legacy __attribute__((visibility("hidden"))) { int mine() { return 1; } }
namespace legacy { int other() { return 2; } }
int u() { return legacy::mine() + legacy::other(); }
