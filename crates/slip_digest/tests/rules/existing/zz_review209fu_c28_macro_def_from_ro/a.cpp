#include "m.h"
namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" int cfun(); } DEF_CFUN(d) }
