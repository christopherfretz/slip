#include "fwd.h"
#define HEAD(x) const char *n = #x; enum class x : int
namespace legacy { namespace { } HEAD(E) { a };
#define K void keep();
K }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
