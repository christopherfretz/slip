#include "fwd.h"
namespace legacy { HEAD(V<int>); }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
