#include "dep/dep.h"
namespace legacy { enum { e1 = DEPK() }; }
int main() { return legacy::e1; }
