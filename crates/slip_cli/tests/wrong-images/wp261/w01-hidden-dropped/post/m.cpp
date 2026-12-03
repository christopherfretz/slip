#include "d.h"
namespace acme { int mine() { return 1; } struct S { virtual void v(); }; void S::v() {} }
using namespace legacy;
using namespace acme;
int u() { return mine() + abs2(1); }
