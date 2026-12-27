#include "dep/dep.h"
namespace legacy { int f() { return 0; } consteval { static_assert(true); } }
int main() { return 0; }
