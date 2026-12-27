#include "fwd.h"
#define HEAD(x) const char *n = #x; class x *p
namespace legacy { extern "C" { void keep(); } HEAD(S); }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
