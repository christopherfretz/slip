#include "fwd.h"
#define HEAD(x) const char *n = #x; int x()
namespace legacy { extern "C" { void keep(); } HEAD(f) { return 1; } }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
