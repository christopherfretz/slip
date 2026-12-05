namespace acme { int x() { return 0; } }
namespace acme { namespace d { extern "C" int cfun(); } }
#include "dep.h"
