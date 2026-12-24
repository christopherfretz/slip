#include "s.h"
namespace app2 { namespace legacy { inline int k() { return 4; } }
#include "u.inc"
inline int f() { return k(); } }
int o() { return app2::f(); }
