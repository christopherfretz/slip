#include "dep/dep.h"
#include "h1.h"
namespace legacy { int g() { extern int e(); return e(); } }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
