#include "dep/dep.h"
#include "h1.h"
namespace legacy { struct F { friend int e(int); }; int e(int); int g() { return e(0); } }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
