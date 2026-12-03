#include "d.h"
namespace acme { extern "C" int cf() { return 1; } }
namespace acme { int mine() { return cf(); } }
using namespace legacy;
using namespace acme;
int u() { return mine() + abs2(1); }
