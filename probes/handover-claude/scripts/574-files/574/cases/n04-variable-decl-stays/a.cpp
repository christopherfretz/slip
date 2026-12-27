#include "dep/dep.h"
namespace legacy { extern int e[DEPK()]; }
int main() { return legacy::e[0]; }
