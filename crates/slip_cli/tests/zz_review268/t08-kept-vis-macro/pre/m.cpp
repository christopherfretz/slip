#include "d.h"
#define VIS_HIDDEN __attribute__((visibility("hidden")))
namespace VIS_HIDDEN legacy { int mine() { return 1; } }
using namespace legacy;
int u() { return mine() + abs2(1); }
