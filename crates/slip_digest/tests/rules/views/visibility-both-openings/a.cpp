#include "dep.h"
namespace legacy __attribute__((__visibility__("default"))) { int mine(); }
using namespace legacy;
int u() { return mine() + abs2(1); }
