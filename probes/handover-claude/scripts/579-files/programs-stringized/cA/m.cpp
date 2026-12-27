#include "fwd.h"
#define HEAD(x) const char *n = #x; class x
#define ALL(...) __VA_ARGS__
namespace legacy { ALL(void keep(); HEAD(S) { };) }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
