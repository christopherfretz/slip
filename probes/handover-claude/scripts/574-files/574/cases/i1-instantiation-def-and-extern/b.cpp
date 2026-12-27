#include "dep/dep.h"
#include "h1.h"
namespace legacy { extern template struct Q<4>; }
int g() { return legacy::Q<4>().v(); }
namespace legacy { int elsewhere() { return 0; } }
