#include "d.h"
namespace legacy __attribute__((availability(macos, introduced=10.1, deprecated=10.2))) { int mine() { return 1; } }
using namespace legacy;
int u() { return mine() + abs2(1); }
