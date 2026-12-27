#include "fwd.h"
namespace legacy { class A::B { }; }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
