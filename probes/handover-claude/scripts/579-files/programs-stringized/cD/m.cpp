#include "fwd.h"
#define HEAD(x) const char *n = #x; class x
namespace legacy { namespace { } HEAD(S) { };
#define K void keep();
K }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
