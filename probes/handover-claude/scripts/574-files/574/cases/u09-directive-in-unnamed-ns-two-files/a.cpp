#include "dep/dep.h"
namespace legacy { int f() { return DEPK(); } namespace { using namespace detail; } }
int main() { return 0; }
