#include "fwd.h"
#define HEAD(x) const char *n = #x; template<> struct x
namespace legacy { extern "C" { void keep(); } HEAD(V<int>) { }; }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
