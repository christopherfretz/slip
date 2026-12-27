#include "fwd.h"
#define HEAD(x) const char *n = #x; enum class x : int
#define OPEN namespace legacy {
OPEN HEAD(E) { a }; }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
