#include "d.h"
#define VIS_HIDDEN __attribute__((visibility("hidden")))
namespace VIS_HIDDEN acme { int mine() { return 1; } }
using namespace legacy;
using namespace acme;
int u() { return mine() + abs2(1); }
