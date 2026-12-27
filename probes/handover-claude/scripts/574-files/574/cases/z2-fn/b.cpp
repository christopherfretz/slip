#include "dep/dep.h"
namespace legacy { int e(); }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
int g() { return legacy::e(); }
