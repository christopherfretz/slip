#include "fwd.h"
namespace legacy { class K { friend int f(); }; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
