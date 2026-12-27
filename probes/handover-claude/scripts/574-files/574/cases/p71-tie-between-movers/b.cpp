#include "dep/dep.h"
namespace legacy { int g() { return 0; } static_assert(true); int h() { return 0; } }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
