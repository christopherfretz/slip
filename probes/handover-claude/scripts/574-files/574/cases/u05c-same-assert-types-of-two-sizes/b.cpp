#include "dep/dep.h"
namespace legacy { namespace { struct T { char a; }; } }
// apart
// apart
namespace legacy { static_assert(sizeof(T) < 9); }
// apart
// apart
namespace legacy { int elsewhere() { return 0; } }
