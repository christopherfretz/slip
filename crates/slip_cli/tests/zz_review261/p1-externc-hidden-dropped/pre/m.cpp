#include "d.h"
namespace legacy __attribute__((visibility("hidden"))) { extern "C" int cf() { return 1; } }
namespace legacy { int mine() { return cf(); } }
using namespace legacy;
int u() { return mine() + abs2(1); }
