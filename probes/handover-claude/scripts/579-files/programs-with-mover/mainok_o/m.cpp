#include "fwd.h"
namespace legacy { class Str { }; }
namespace legacy { int other() { return 1; } }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
