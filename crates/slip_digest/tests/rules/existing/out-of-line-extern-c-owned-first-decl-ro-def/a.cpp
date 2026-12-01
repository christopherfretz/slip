namespace acme { int x() { return 0; } }
namespace legacy { namespace d { extern "C" int cfun(); } }
#include "dep.h"
