#include "fwd.h"
namespace legacy { HEAD(S) { }; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
