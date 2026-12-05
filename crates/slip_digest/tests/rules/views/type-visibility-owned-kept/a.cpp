#include "dep.h"
namespace legacy __attribute__((type_visibility("default"))) { int mine(); }
using namespace legacy;
int u() { return mine() + abs2(1); }
