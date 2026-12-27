#include "fwd.h"
namespace legacy { int HEAD(f)() { return 0; } }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
