#include "dep/dep.h"
namespace legacy { static int e() { return DEPK(); } }
int main() { return legacy::e(); }
