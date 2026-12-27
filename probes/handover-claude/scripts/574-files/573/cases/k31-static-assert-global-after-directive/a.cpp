#include "dep/dep.h"
using namespace legacy;
static_assert(DEPK() == 4);
int main() { return 0; }
// apart
// apart
namespace legacy { int unrelated() { return 0; } }
