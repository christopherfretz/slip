#include "fwd.h"
namespace legacy {
#define BOTH void keep(); int HEAD() { return 3; }
BOTH
}
namespace legacy { int u2(); int uu() { return u2(); } }
namespace legacy { int other() { return 1; } }
void legacy::keep() { }
int main() { return legacy::other() + legacy::uu(); }
