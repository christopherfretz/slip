#include "d.h"
namespace legacy __attribute__((type_visibility("hidden"))) { int mine(); }
using namespace legacy;
int u() { return mine() + abs2(1); }
