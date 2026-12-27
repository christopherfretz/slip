#include "fwd.h"
namespace legacy { HEAD(E) { a }; }
namespace legacy { int other() { return 1; } }
int main() { return legacy::other(); }
