#include "d.h"
namespace legacy { struct P { int a, b; }; }
namespace legacy __attribute__((visibility("hidden"))) { auto [r, t] = P{1, 2}; }
namespace legacy { int mine() { return r + t; } }
using namespace legacy;
int u() { return mine() + abs2(1); }
