#include "fwd.h"
namespace legacy { template<class T> int f(T) { return 1; } }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
