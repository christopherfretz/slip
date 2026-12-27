#include "fwd.h"
namespace legacy { class S { }; class S *p; S *q; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
