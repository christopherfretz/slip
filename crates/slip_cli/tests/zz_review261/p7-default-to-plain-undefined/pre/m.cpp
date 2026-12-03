#include "d.h"
namespace legacy __attribute__((visibility("default"))) { int und(); }
using namespace legacy;
int u() { return und() + abs2(1); }
