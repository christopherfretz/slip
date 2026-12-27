#include "fwd.h"
namespace legacy { USE(S) }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
