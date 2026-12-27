#include "dep/dep.h"
#include "h1.h"
namespace legacy { extern template int t<4>(); }
int g() { return legacy::t<4>(); }
namespace legacy { int elsewhere() { return 0; } }
