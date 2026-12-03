#include "d.h"
namespace acme { struct P { int a, b; }; }
namespace acme { auto [r, t] = P{1, 2}; }
namespace acme { int mine() { return r + t; } }
using namespace legacy;
using namespace acme;
int u() { return mine() + abs2(1); }
