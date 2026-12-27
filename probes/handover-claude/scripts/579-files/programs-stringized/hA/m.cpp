#include "fwd.h"
#define NAMED(x) class x { public: const char *name = #x; }
#define ALL(...) __VA_ARGS__
namespace legacy { ALL(void keep(); NAMED(S);) }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
