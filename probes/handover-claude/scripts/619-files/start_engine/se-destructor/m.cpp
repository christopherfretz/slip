#include "dep/dep.h"
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
void (*pb)() = &reg<long>; void (*pa)() = &reg<int>; int zz = sizeof(K<int>);
int main() { return 0; }

