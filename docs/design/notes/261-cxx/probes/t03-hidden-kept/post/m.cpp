#include "d.h"
namespace acme __attribute__((visibility("hidden"))) { int mine() { return 1; } }
using namespace legacy;
using namespace acme;
int u() { return mine() + abs2(1); }
