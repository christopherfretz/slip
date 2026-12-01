#include "dep.h"
namespace acme { int x() { return 0; } }
namespace acme { int d::cfun() { return 1; } }
namespace legacy { int y() { return 0; } }
