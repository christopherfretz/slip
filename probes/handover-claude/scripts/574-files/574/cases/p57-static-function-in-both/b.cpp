#include "dep/dep.h"
namespace legacy { static int e() { return 4; } int g() { return e(); } }
namespace legacy { int elsewhere() { return 0; } }
