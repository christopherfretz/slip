#include "dep.h"
namespace legacy { int mine(); }
using namespace legacy;
int u() { return mine() + abs2(1); }
