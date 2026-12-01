#include "m.h"
namespace acme { int x() { return 0; } }
namespace acme { namespace d { extern "C" int cfun(); } DEF_CFUN(d) }
