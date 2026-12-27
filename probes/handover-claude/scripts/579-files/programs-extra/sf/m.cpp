#include "fwd.h"
namespace legacy { HEAD(f) { return 1; } }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
