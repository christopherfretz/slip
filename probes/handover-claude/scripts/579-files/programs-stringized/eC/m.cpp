#include "fwd.h"
#define HEAD(x) const char *n = #x; enum class x : int
namespace legacy { extern "C" { void keep(); } HEAD(E) { a }; }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
