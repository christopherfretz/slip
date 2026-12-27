#include "fwd.h"
#define HEAD(x) const char *n = #x; template<class T> struct x
#define OPEN namespace legacy {
OPEN HEAD(V) { }; }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
