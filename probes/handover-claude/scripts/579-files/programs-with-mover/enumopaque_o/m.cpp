#include "fwd.h"
namespace legacy { enum class E : int; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
