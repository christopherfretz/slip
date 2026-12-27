#include "fwd.h"
#define HEAD(x) const char *n = #x; int g() { return x(); }
namespace legacy { namespace { } HEAD(f)
#define K void keep();
K }
namespace legacy { int f() { return 1; } }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
