#include "fwd.h"
namespace legacy { HEAD(S); }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
