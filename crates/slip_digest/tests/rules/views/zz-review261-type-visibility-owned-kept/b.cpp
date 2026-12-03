#include "dep.h"
namespace acme __attribute__((type_visibility("default"))) { int mine(); }
using namespace legacy;
using namespace acme;
int u() { return mine() + abs2(1); }
