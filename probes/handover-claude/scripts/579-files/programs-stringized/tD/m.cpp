#include "fwd.h"
#define HEAD(x) const char *n = #x; template<class T> struct x
namespace legacy { namespace { } HEAD(V) { };
#define K void keep();
K }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
