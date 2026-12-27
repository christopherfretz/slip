#include "fwd.h"
#define HEAD(x) const char *n = #x; template<> struct x
#define ALL(...) __VA_ARGS__
namespace legacy { ALL(void keep(); HEAD(V<int>) { };) }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
