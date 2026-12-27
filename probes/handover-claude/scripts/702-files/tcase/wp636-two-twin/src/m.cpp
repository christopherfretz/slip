#include "dep/dep.h"
#define OPEN namespace legacy
#define BOTH(N) OPEN { namespace { int f(); } } namespace N { namespace { int f() { return 3; } } }
BOTH(legacy)
namespace legacy { inline int pick(int) { return 5; } }
namespace legacy { int go() { return f() + PICK(); } }
int g();
int main() { return legacy::go() - g(); }
