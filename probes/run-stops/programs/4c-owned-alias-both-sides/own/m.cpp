#include "d.h"
namespace legacy { inline int k() { return 3; } }
namespace n = legacy;
int main() { return n::k() + n::d(); }
