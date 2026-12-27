#include "fwd.h"
#define HEAD(x) const char *n = #x; int x()
#define OPEN namespace legacy {
OPEN HEAD(f) { return 1; } }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
