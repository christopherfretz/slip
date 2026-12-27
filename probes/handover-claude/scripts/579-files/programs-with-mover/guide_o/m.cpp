#include "fwd.h"
namespace legacy { G(int) -> G<long>; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
