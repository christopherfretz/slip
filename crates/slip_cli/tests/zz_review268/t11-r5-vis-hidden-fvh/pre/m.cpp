#include "d.h"
namespace legacy { int mine() { return 1; } }
using namespace legacy;
int u() { return mine() + abs2(1); }
