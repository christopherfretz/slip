#include "fwd.h"
#define HEAD(x) const char *n = #x; int x()
namespace legacy { namespace { } HEAD(f) { return 1; }
#define K void keep();
K }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
