#include "dep.h"
namespace acme __attribute__((__visibility__("default"))) { int mine(); }
using namespace legacy;
using namespace acme;
int u() { return mine() + abs2(1); }
