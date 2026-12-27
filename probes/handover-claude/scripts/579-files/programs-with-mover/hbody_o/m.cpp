#include "fwd.h"
namespace legacy { HEAD; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
