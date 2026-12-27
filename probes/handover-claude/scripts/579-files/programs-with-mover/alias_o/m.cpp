#include "fwd.h"
namespace legacy { using A = int; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
