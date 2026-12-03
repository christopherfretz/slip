#include "dep/ro.h"
namespace legacy { int d3() { return 3; } }
namespace acme { int mv() { return legacy::d3(); } }
