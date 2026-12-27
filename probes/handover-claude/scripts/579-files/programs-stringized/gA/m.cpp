#include "fwd.h"
#define HEAD(x) const char *n = #x; int g() { return x(); }
#define ALL(...) __VA_ARGS__
namespace legacy { ALL(void keep(); HEAD(f)) }
namespace legacy { int f() { return 1; } }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
