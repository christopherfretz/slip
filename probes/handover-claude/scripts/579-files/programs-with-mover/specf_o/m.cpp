#include "fwd.h"
namespace legacy { template<> int f<int>(int) { return 1; } }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
