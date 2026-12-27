#include "fwd.h"
namespace legacy { enum class E : int { a }; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
