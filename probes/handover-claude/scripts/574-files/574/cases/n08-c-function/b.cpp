#include "dep/dep.h"
#include "h1.h"
namespace legacy { extern "C" int e(); }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
int g() { return legacy::e(); }
