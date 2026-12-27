#include "fwd.h"
namespace legacy { template<> struct V<int> { int n = 4; }; }
int legacy::keep() { return V<int>().n; }
int main() { return legacy::keep(); }

namespace legacy { int other() { return 1; } }
int zuse() { return legacy::other(); }
