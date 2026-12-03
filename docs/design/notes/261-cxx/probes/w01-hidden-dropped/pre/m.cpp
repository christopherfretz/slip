#include "d.h"
namespace legacy __attribute__((visibility("hidden"))) { int mine() { return 1; } struct S { virtual void v(); }; void S::v() {} }
using namespace legacy;
int u() { return mine() + abs2(1); }
