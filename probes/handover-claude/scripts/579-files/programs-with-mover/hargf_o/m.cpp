#include "fwd.h"
namespace legacy { int HEAD(f)() { return 1; } }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
