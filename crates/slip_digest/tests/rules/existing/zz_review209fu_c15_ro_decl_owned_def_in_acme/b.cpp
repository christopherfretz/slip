#include "dep.h"
namespace acme { int x() { return 0; } }
namespace acme { int d::cfun() { return 1; } int y() { return 0; } }
