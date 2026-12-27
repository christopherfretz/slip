#include "dep/dep.h"
namespace legacy { extern template struct DQ<4>; }
int g() { return legacy::DQ<4>::v; }
namespace legacy { int elsewhere() { return 0; } }
