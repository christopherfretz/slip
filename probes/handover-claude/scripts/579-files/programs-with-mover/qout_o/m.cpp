#include "fwd.h"
class legacy::S { };
int legacy::f() { return 1; }
template<> struct legacy::T1<int> { };

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
