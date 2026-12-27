#include "fwd.h"
namespace legacy { template<> struct V<int> { }; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
