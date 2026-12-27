#include "fwd.h"
#define HEAD(x) const char *n = #x; class x
#define OPEN namespace legacy {
OPEN HEAD(S) { }; }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
