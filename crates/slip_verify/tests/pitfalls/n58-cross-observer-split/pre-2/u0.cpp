#include "dep/d.h"
namespace legacy { inline int f0() { return 0; } }
int r = legacy::f0() + legacy::hook(1);
