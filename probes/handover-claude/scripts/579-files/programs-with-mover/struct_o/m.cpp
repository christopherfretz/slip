#include "fwd.h"
namespace legacy { struct U { int a; }; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
