#include "fwd.h"
#define HEAD(x) const char *n = #x; enum class x : int
#define ALL(...) __VA_ARGS__
namespace legacy { ALL(void keep(); HEAD(E) { a };) }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
