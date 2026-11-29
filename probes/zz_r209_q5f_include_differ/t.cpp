#include "side.h"
namespace acme { int x() { return 0; } }
#ifdef B
namespace acme { namespace d { struct C { int f(); }; }
#include "def.h"
}
#else
namespace legacy { namespace d { struct C { int f(); };
#include "def.h"
} }
#endif
